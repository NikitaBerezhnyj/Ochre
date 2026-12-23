# Materials, parts, bones and clips are identified by name

Commands and references in the project file use names, unique within each kind; renaming updates every reference. An AI can then use something it created earlier in the same batch without waiting for an id, and the file stays readable. Generated ids were rejected for that reason. Faces have no names, so they have numeric ids that are never reused.
