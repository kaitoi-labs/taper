# Working with the engine

For modeling, use the [model-solids skill](.agents/skills/model-solids/SKILL.md) and [runnable examples](examples). Keep authored designs and their outputs together in a separate workspace.

For development, see the [source map](src/README.md). The package name in Cargo.toml determines the executable, script suffix and examples. Keep a single operation specification and a single evaluator across Rust, the CLI and WebAssembly. Preserve the distinction between the parametric design, CAD surfaces and display tessellation. Verify the exported geometry independently before making accuracy claims.
