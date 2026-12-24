use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

/// A running `ochre mcp`, spoken to one JSON-RPC message per line.
struct Server {
    process: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    last_id: u32,
}

impl Server {
    /// Starts it in an empty directory of its own and returns what it says about itself.
    fn start(test: &str) -> (Self, PathBuf, Value) {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut process = Command::new(env!("CARGO_BIN_EXE_ochre"))
            .arg("mcp")
            .current_dir(&dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut server = Self {
            input: process.stdin.take().unwrap(),
            output: BufReader::new(process.stdout.take().unwrap()),
            process,
            last_id: 0,
        };
        let about = server.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "test", "version": "0"},
            }),
        );
        server.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        (server, dir, about)
    }

    fn send(&mut self, message: &Value) {
        writeln!(self.input, "{message}").unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.last_id += 1;
        let id = self.last_id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let mut reply: Value = serde_json::from_str(&line).expect("a JSON-RPC reply");
        assert_eq!(reply["id"], id, "{reply}");
        assert!(reply.get("error").is_none(), "{reply}");
        reply["result"].take()
    }

    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        self.request("tools/call", json!({"name": tool, "arguments": arguments}))
    }

    /// The text of a tool call that must succeed.
    fn ok(&mut self, tool: &str, arguments: Value) -> String {
        let result = self.call(tool, arguments);
        assert_ne!(result["isError"], true, "{result}");
        result["content"][0]["text"].as_str().unwrap().to_owned()
    }

    /// The message of a tool call that must fail.
    fn fails(&mut self, tool: &str, arguments: Value) -> String {
        let result = self.call(tool, arguments);
        assert_eq!(result["isError"], true, "{result}");
        result["content"][0]["text"].as_str().unwrap().to_owned()
    }

    /// Closing its input ends the server, which must have said nothing more.
    fn stop(self) {
        let Self {
            mut process,
            input,
            output,
            ..
        } = self;
        drop(input);
        assert_eq!(output.lines().count(), 0);
        assert!(process.wait().unwrap().success());
    }
}

#[test]
fn creates_changes_inspects_and_renders_a_model() {
    let (mut server, dir, _) = Server::start("mcp_flow");

    let created = server.ok("open_project", json!({"path": "m.ochre"}));
    assert!(created.starts_with("created "), "{created}");
    assert!(created.contains("mcp_flow"), "{created}");

    let applied = server.ok(
        "apply",
        json!({"commands": [
            {"type": "add_material", "name": "skin", "color": [0.8, 0.6, 0.5]},
            {"type": "add_box", "name": "body", "material": "skin",
             "size": [1.0, 2.0, 0.5], "position": [0.0, 1.0, 0.0]},
        ]}),
    );
    assert_eq!(applied, "applied 2 command(s)");

    let summary: Value = serde_json::from_str(&server.ok("inspect", json!({}))).unwrap();
    assert_eq!(summary["parts"][0]["name"], "body");
    assert_eq!(summary["bounds"]["max"], json!([0.5, 2.0, 0.25]));
    let detail: Value =
        serde_json::from_str(&server.ok("inspect", json!({"part": "body"}))).unwrap();
    assert_eq!(
        detail["parts"][0]["part_space"]["faces"]
            .as_array()
            .unwrap()
            .len(),
        6
    );

    for arguments in [
        json!({}),
        json!({"views": ["front", "top"], "size": 128, "labels": "body"}),
    ] {
        let result = server.call("render", arguments);
        let image = &result["content"][0];
        assert_eq!(image["type"], "image", "{result}");
        assert_eq!(image["mimeType"], "image/png");
        // How every PNG starts, in base64.
        assert!(image["data"].as_str().unwrap().starts_with("iVBORw0KGgo"));
    }

    server.ok(
        "apply",
        json!({"commands": [
            {"type": "add_skeleton", "preset": "humanoid", "height": 2.0},
            {"type": "set_part_bone", "name": "body", "bone": "Chest"},
            {"type": "add_clip", "name": "bow", "length": 1.0, "loop": true},
            {"type": "set_keyframe", "clip": "bow", "time": 0.5,
             "pose": {"Chest": {"rotation": [30, 0, 0]}}},
        ]}),
    );
    let summary: Value = serde_json::from_str(&server.ok("inspect", json!({}))).unwrap();
    assert_eq!(summary["parts"][0]["bone"], "Chest");
    assert_eq!(summary["bones"][0]["name"], "Hips");
    assert_eq!(summary["clips"][0]["loop"], true);
    assert_eq!(summary["clips"][0]["keyframes"][0]["easing"], "linear");
    let result = server.call("render", json!({"views": ["front"], "bones": true}));
    assert_eq!(result["content"][0]["type"], "image", "{result}");
    let result = server.call(
        "render_clip",
        json!({"clip": "bow", "view": "left", "frames": 4}),
    );
    assert_eq!(result["content"][0]["type"], "image", "{result}");
    assert_eq!(
        result["content"][1]["text"],
        "frames at 0, 0.25, 0.5, 0.75 s"
    );
    let posed: Value =
        serde_json::from_str(&server.ok("inspect", json!({"clip": "bow", "time": 0.5}))).unwrap();
    assert_eq!(posed["bones"][3]["name"], "Neck");
    assert_eq!(posed["bones"][3]["head"], json!([0.0, 1.60785, 0.12]));
    assert_ne!(posed["bounds"], summary["bounds"]);
    let error = server.fails("inspect", json!({"time": 0.5}));
    assert!(error.contains("name the clip"), "{error}");
    let error = server.fails("render_clip", json!({"clip": "run"}));
    assert!(error.contains("bow"), "{error}");

    let exported = server.ok("export", json!({"path": "m.glb"}));
    assert!(exported.starts_with("wrote "), "{exported}");
    assert!(
        std::fs::read(dir.join("m.glb"))
            .unwrap()
            .starts_with(b"glTF")
    );
    server.ok("export", json!({"path": "m.fbx"}));
    assert!(
        std::fs::read(dir.join("m.fbx"))
            .unwrap()
            .starts_with(b"Kaydara FBX Binary")
    );
    let error = server.fails("export", json!({"path": "m.obj"}));
    assert!(error.contains(".glb or .fbx"), "{error}");

    let opened = server.ok("open_project", json!({"path": dir.join("m.ochre")}));
    assert!(opened.starts_with("opened "), "{opened}");
    server.stop();
}

#[test]
fn imports_a_picture_by_its_path_as_the_server_sees_it() {
    let (mut server, dir, _) = Server::start("mcp_picture");
    server.ok("open_project", json!({"path": "m.ochre"}));
    // Any PNG will do; a render is one at hand.
    let rendered = Command::new(env!("CARGO_BIN_EXE_ochre"))
        .args(["render", "m.ochre", "logo.png", "--size", "64"])
        .current_dir(&dir)
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(rendered.success());
    server.ok(
        "apply",
        json!({"commands": [{"type": "add_picture", "name": "logo", "file": "logo.png"}]}),
    );
    let summary: Value = serde_json::from_str(&server.ok("inspect", json!({}))).unwrap();
    assert_eq!(summary["pictures"][0]["name"], "logo");
    server.stop();
}

#[test]
fn failures_are_tool_errors_that_change_nothing() {
    let (mut server, dir, _) = Server::start("mcp_errors");

    let error = server.fails("inspect", json!({}));
    assert!(error.contains("call open_project"), "{error}");

    server.ok("open_project", json!({"path": "m.ochre"}));
    let before = std::fs::read(dir.join("m.ochre")).unwrap();
    let good = json!({"type": "add_material", "name": "skin", "color": [1, 1, 1]});
    let error = server.fails(
        "apply",
        json!({"commands": [good, {"type": "delete_part", "name": "tail"}]}),
    );
    assert!(error.contains("command 2 of 2"), "{error}");
    assert!(error.contains("no parts yet"), "{error}");
    let error = server.fails("apply", json!({"commands": [{"type": "explode"}]}));
    assert!(error.contains("expected one of"), "{error}");
    assert_eq!(std::fs::read(dir.join("m.ochre")).unwrap(), before);

    let error = server.fails("render", json!({"views": ["side"]}));
    assert!(error.contains("three-quarter"), "{error}");

    // A file that is not a project is not taken over.
    std::fs::write(dir.join("notes.txt"), "keep me").unwrap();
    let error = server.fails("open_project", json!({"path": "notes.txt"}));
    assert!(error.contains("not a valid project"), "{error}");
    assert_eq!(
        std::fs::read_to_string(dir.join("notes.txt")).unwrap(),
        "keep me"
    );
    server.stop();
}

#[test]
fn describes_itself_well_enough_to_need_no_documentation() {
    let (mut server, _, about) = Server::start("mcp_about");

    assert_eq!(about["serverInfo"]["name"], "ochre");
    let instructions = about["instructions"].as_str().unwrap();
    for convention in ["Y up", "face +Z", "left is +X", "X, then Y, then Z"] {
        assert!(instructions.contains(convention), "{instructions}");
    }

    let listed = server.request("tools/list", json!({}));
    let tools = listed["tools"].as_array().unwrap();
    let mut names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "apply",
            "export",
            "inspect",
            "open_project",
            "render",
            "render_clip"
        ]
    );

    let schema = &tools.iter().find(|t| t["name"] == "apply").unwrap()["inputSchema"];
    let items = &schema["properties"]["commands"]["items"];
    let pointer = items["$ref"].as_str().unwrap().trim_start_matches('#');
    let commands = schema.pointer(pointer).unwrap()["oneOf"]
        .as_array()
        .unwrap();
    for command in commands {
        let kind = &command["properties"]["type"]["const"];
        assert!(kind.is_string(), "{command}");
        assert!(command["description"].is_string(), "{kind} has no text");
    }
    assert!(
        commands
            .iter()
            .any(|c| c["properties"]["type"]["const"] == "add_box")
    );
    server.stop();
}
