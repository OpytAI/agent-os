"""abi_library — project one contract into many languages, compile-validate the code
projections, and gate drift (SYSTEMS.md, B2).

For each language it:
  1. runs the projector over the contract → `<name>.gen.<ext>` (always fresh — B1),
  2. for rust/zig, wraps the output in a library + a build_test, so an invalid
     projection is a failed build (the compiler validates the generator's output),
  3. mirrors every projection into `gen/` behind a `write_source_files` diff gate, so
     an editor-visible copy stays honest and any hand-edit is a failed test (B2).

Consumers depend on the library target (`//memcontainers/contracts:mc_rust`, …) — the fresh genrule
output — never the committed `gen/` copy, so the binding a build uses is never stale.
"""

load("@aspect_bazel_lib//lib:write_source_files.bzl", "write_source_files")
load("@bazel_skylib//rules:build_test.bzl", "build_test")
load("@rules_cc//cc:defs.bzl", "cc_library")
load("@rules_rust//rust:defs.bzl", "rust_library")
load("@rules_zig//zig:defs.bzl", "zig_library")

_EXT = {
    "rust": "rs",
    "zig": "zig",
    "ts": "ts",
    "elixir": "ex",
    "luau": "luau",
    "luau_types": "types.luau",
    "c": "h",
    "md": "md",
    "asyncapi": "asyncapi.yaml",
    "openapi": "openapi.yaml",
}

def abi_library(name, contract, langs, extra_contracts = []):
    """Project `contract` into each of `langs`. `name` is the module id (mc/env/ctl/wire/constants).

    `extra_contracts` are additional KDL files, merged in listed order before `contract`.
    Same grouping name folds children; a child with a conflicting value fails the projector.
    """
    sync_targets = []
    for lang in langs:
        ext = _EXT[lang]
        gen = "%s_%s_gen" % (name, lang)
        out = "%s.gen.%s" % (name, ext)

        # The projector emits one (module, lang) to stdout. Deterministic: same inputs
        # → byte-identical output, so the diff gate below is stable (A7/B2).
        contracts = extra_contracts + [contract]
        projector_srcs = list(contracts)
        if name == "wire":
            projector_srcs.append("control.kdl")
            projector_srcs.append("sidecar.kdl")

        native.genrule(
            name = gen,
            srcs = projector_srcs,
            outs = [out],
            tools = ["//memcontainers/contracts/codegen:projector"],
            cmd = "$(location //memcontainers/contracts/codegen:projector) --module {m} --lang {l} {flags} > $@".format(
                m = name,
                l = lang,
                flags = " ".join(["--contract $(location %s)" % src for src in contracts]),
            ),
        )

        # Compile-validate the code projections (the generator's output must be real
        # source). Text projections (ts/md/asyncapi) are gated by diff only until their
        # compiler lane lands (ts: the JS host).
        if lang == "rust":
            rust_library(
                name = "%s_rust" % name,
                srcs = [":%s" % gen],
                crate_root = ":%s" % gen,
                edition = "2021",
                visibility = ["//visibility:public"],
            )
            build_test(name = "%s_rust_build_test" % name, targets = [":%s_rust" % name])
        elif lang == "zig":
            zig_library(
                name = "%s_zig" % name,
                main = ":%s" % gen,
                visibility = ["//visibility:public"],
            )
            build_test(name = "%s_zig_build_test" % name, targets = [":%s_zig" % name])
        elif lang == "c":
            cc_library(
                name = "%s_c" % name,
                hdrs = [":%s" % gen],
                visibility = ["//visibility:public"],
            )
            build_test(name = "%s_c_build_test" % name, targets = [":%s_c" % name])
        elif lang == "luau_types":
            # A types-only module the analyzer reads; images and tests take the fresh output.
            native.filegroup(
                name = "%s_luau_types" % name,
                srcs = [":%s" % gen],
                visibility = ["//visibility:public"],
            )
        elif lang == "luau":
            # Luau projections are VFS source consumed by the real /bin/luau in image E2E tests.
            # Keep a named target so images/libraries depend on the fresh action output, never gen/.
            native.filegroup(
                name = "%s_luau" % name,
                srcs = [":%s" % gen],
                visibility = ["//visibility:public"],
            )

        # B2 drift gate per language — tests name as `<module>_<lang>_sync_test`
        # (e.g. `git_md_sync_test`), not opaque `<module>_sync_N_test` indices.
        sync_name = "%s_%s_sync" % (name, lang)
        write_source_files(
            name = sync_name,
            files = {
                "gen/%s" % out: ":%s" % gen,
            },
            suggested_update_target = "//memcontainers/contracts:%s_sync" % name,
            visibility = ["//visibility:public"],
        )
        sync_targets.append(":%s" % sync_name)

    # Umbrella update: `bazel run //memcontainers/contracts:<name>_sync` rewrites every lang.
    write_source_files(
        name = "%s_sync" % name,
        additional_update_targets = sync_targets,
        visibility = ["//visibility:public"],
    )
