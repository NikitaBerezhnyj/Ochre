# One project model and one command set for every interface

`ochre-core` owns the project. The window, the CLI and the MCP server change it only by applying `Command` values, which gives undo and redo and keeps the AI and the person looking at the same thing. When the app has the project open, the CLI and MCP send commands to it over a local connection; letting the app reload a changed file was rejected because it loses unsaved edits.
