import { expect, test } from "bun:test";
import { type Metadata, shippedCrates, textsFor } from "./notices";

type Edge = [name: string, kind: string | null];

function crate(name: string, uses: Edge[], source = "registry", kind = "lib") {
  return {
    package: {
      id: name,
      name,
      version: "1.0.0",
      license: "MIT",
      license_file: null,
      manifest_path: `/crates/${name}/Cargo.toml`,
      source: source || null,
      targets: [{ kind: [kind] }],
    },
    node: {
      id: name,
      deps: uses.map(([pkg, kind]) => ({ pkg, dep_kinds: [{ kind }] })),
    },
  };
}

test("credits what is compiled into the app, and only that", () => {
  const uses: Edge[] = [
    ["ours", null],
    ["builder", "build"],
    ["tester", "dev"],
  ];
  const all = [
    crate("audie-app", uses, ""),
    crate(
      "ours",
      [
        ["linked", null],
        ["macros", null],
        ["vendored", null],
      ],
      "",
    ),
    crate("linked", [["deep", null]]),
    crate("deep", []),
    crate("macros", [["quoted", null]], "registry", "proc-macro"),
    crate("quoted", []),
    crate("builder", []),
    crate("tester", []),
  ];
  const vendored = crate("vendored", [], "");
  vendored.package.manifest_path = "/repo/desktop/vendor/vendored/Cargo.toml";
  all.push(vendored);
  const metadata: Metadata = {
    packages: all.map((one) => one.package),
    resolve: { nodes: all.map((one) => one.node) },
  };
  expect(shippedCrates(metadata).map(({ name }) => name)).toEqual([
    "linked 1.0.0",
    "vendored 1.0.0",
    "deep 1.0.0",
  ]);
});

test("each Mac has the notices of the ONNX Runtime it carries", () => {
  const runtimes = (target: string) =>
    textsFor(target).flatMap(({ onnxRuntime }) => onnxRuntime ?? []);
  expect(runtimes("x86_64-apple-darwin")).toEqual(["1.23.2", "1.23.2"]);
  expect(runtimes("aarch64-apple-darwin")).toEqual(["1.31.0", "1.31.0"]);
});
