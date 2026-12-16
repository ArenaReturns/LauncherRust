import { execFileSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { run } from "@tauri-apps/cli";
import pkg from "../package.json" with { type: "json" };
import { identity, verifyMac } from "./release.mjs";

const platform = process.argv[2];
const beta = process.argv.includes("--beta");
const config = identity(beta);
const overlay = JSON.stringify(config);
const exec = (command, ...args) => execFileSync(command, args, { stdio: "inherit" });

async function build(...args) {
  // The Tauri CLI changes the working directory to src-tauri.
  const root = process.cwd();
  await run(["build", "--config", overlay, ...args, "--", "--locked"]);
  process.chdir(root);
}

if (platform === "linux") {
  exec("bash", "scripts/build-appimage.sh", overlay, config.productName);
} else if (platform === "mac" && process.platform === "darwin") {
  exec("rustup", "target", "add", "x86_64-apple-darwin", "aarch64-apple-darwin");
  await build("--target", "universal-apple-darwin", "--bundles", "app,dmg");
  verifyMac(beta);
} else if (platform === "windows" && process.platform === "win32") {
  await build("--bundles", "nsis");
} else if (platform === "windows" && process.platform === "linux") {
  const target = "x86_64-pc-windows-gnu";
  exec("rustup", "target", "add", target);
  await build("--target", target, "--no-bundle");

  // MinGW links the WebView2 loader dynamically. Keep it beside the executable.
  mkdirSync("dist-windows", { recursive: true });
  const output = `dist-windows/${config.productName.replaceAll(" ", "")}-${pkg.version}-windows-x64.zip`;
  exec(
    "bsdtar",
    "-acf",
    output,
    "LICENSE",
    "-C",
    `src-tauri/target/${target}/release`,
    (config.mainBinaryName ?? pkg.name) + ".exe",
    "WebView2Loader.dll"
  );
  console.log(output);
} else {
  throw Error(`Cannot build ${platform} on ${process.platform}.`);
}
