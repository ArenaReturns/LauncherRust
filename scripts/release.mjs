import { copyFileSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { join } from "node:path";
import { execFileSync } from "node:child_process";
import pkg from "../package.json" with { type: "json" };
import configFile from "../src-tauri/tauri.conf.json" with { type: "json" };
const { version } = pkg;

const release = "release";
const mac = process.platform === "darwin";
const bundleDir = join("src-tauri/target", mac ? "universal-apple-darwin" : "", "release/bundle");
const cdn = "https://launcher.cdn.arenareturns.com/launcher";
const endpoint = cdn + "/latest.json";
const tag = "v" + version;
const name = "ArenaReturns-" + version;
const sources = {
  "windows-x86_64": name + "-Setup.exe",
  "linux-x86_64": name + ".AppImage",
  "darwin-x86_64": name + ".app.tar.gz",
  "darwin-aarch64": name + ".app.tar.gz"
};

function required(key) {
  const value = process.env[key]?.trim();
  if (!value) throw Error("Variable absente : " + key);
  return value;
}

function config() {
  if (process.env.GITHUB_REF_NAME !== tag) throw Error("Tag attendu : " + tag);
  const metadata = JSON.parse(
    execFileSync("cargo", ["metadata", "--locked", "--format-version", "1", "--no-deps"], {
      cwd: "src-tauri",
      encoding: "utf8"
    })
  );
  const crate = metadata.packages.find((p) => p.name === pkg.name);
  if (crate?.version !== version) throw Error("Versions Cargo et npm différentes");
  const pubkey = required("TAURI_SIGNING_PUBLIC_KEY");
  const bundle = { createUpdaterArtifacts: true };
  if (process.platform === "win32" && process.env.WINDOWS_CERTIFICATE_THUMBPRINT) {
    bundle.windows = {
      certificateThumbprint: process.env.WINDOWS_CERTIFICATE_THUMBPRINT,
      digestAlgorithm: "sha256",
      timestampUrl: "http://timestamp.digicert.com"
    };
  }
  writeFileSync(
    "src-tauri/release.conf.json",
    JSON.stringify({
      bundle,
      plugins: { updater: { ...configFile.plugins.updater, endpoints: [endpoint], pubkey } }
    })
  );
}

function verifyMac() {
  const app = join(bundleDir, "macos", configFile.productName + ".app");
  const executable = execFileSync(
    "/usr/libexec/PlistBuddy",
    ["-c", "Print :CFBundleExecutable", join(app, "Contents/Info.plist")],
    { encoding: "utf8" }
  ).trim();
  execFileSync("lipo", ["-verify_arch", "arm64", "x86_64", join(app, "Contents/MacOS", executable)]);
  execFileSync("codesign", ["--verify", "--all-architectures", "--deep", "--strict", app]);
}

function collect() {
  mkdirSync(release, { recursive: true });
  function take(dir, suffix, filename, signed = true) {
    const matches = readdirSync(join(bundleDir, dir)).filter((p) => p.endsWith(suffix));
    if (matches.length !== 1) throw Error("Paquet absent ou ambigu : " + suffix);
    const file = join(bundleDir, dir, matches[0]);
    copyFileSync(file, join(release, filename));
    if (signed) copyFileSync(file + ".sig", join(release, filename + ".sig"));
  }
  if (mac) {
    verifyMac();
    take("dmg", ".dmg", name + ".dmg", false);
    take("macos", ".app.tar.gz", sources["darwin-aarch64"]);
  } else if (process.platform === "linux") take("appimage", ".AppImage", sources["linux-x86_64"]);
  else take("nsis", "-setup.exe", sources["windows-x86_64"]);
}

function manifest() {
  if (process.env.GITHUB_REF_NAME !== tag) throw Error("Tag attendu : " + tag);
  const platforms = {};
  const files = new Set([...Object.values(sources), name + ".dmg"]);
  for (const file of files) {
    const stat = statSync(join(release, file));
    if (!stat.isFile() || !stat.size) throw Error("Paquet vide : " + file);
  }
  for (const [platform, file] of Object.entries(sources)) {
    const signature = readFileSync(join(release, file + ".sig"), "utf8").trim();
    // Catch missing version metadata in CI. Tauri authenticates it on the device.
    const comment = Buffer.from(signature, "base64").toString("utf8").split(/\r?\n/)[2];
    if (!comment?.split("\t").includes("version:" + version))
      throw Error("Version de signature incorrecte : " + file);
    platforms[platform] = {
      signature,
      url: cdn + "/" + version + "/" + file
    };
  }
  writeFileSync(join(release, "latest.json"), JSON.stringify({ version, platforms }, null, 2));
  return files;
}

async function publish() {
  const stable = /^\d+\.\d+\.\d+$/;
  if (!stable.test(version)) throw Error("Version stable attendue");
  const files = manifest();
  const bucket = required("S3_BUCKET");
  const origin = required("S3_ENDPOINT");
  if (new URL(origin).protocol !== "https:") throw Error("S3_ENDPOINT doit utiliser HTTPS");
  const current = await fetch(endpoint, { cache: "no-store", signal: AbortSignal.timeout(15_000) });
  if (current.ok) {
    const previous = (await current.json()).version;
    if (!stable.test(previous) || version.localeCompare(previous, "en", { numeric: true }) <= 0)
      throw Error("Version déjà publiée ou dépassée : " + version);
  } else if (current.status !== 404) {
    throw Error("Lecture de la version actuelle impossible : HTTP " + current.status);
  }
  const upload = (file, key, type, cache) => {
    execFileSync(
      "aws",
      [
        "--endpoint-url",
        origin,
        "s3",
        "cp",
        join(release, file),
        `s3://${bucket}/launcher/${key}`,
        "--content-type",
        type,
        "--cache-control",
        cache,
        "--only-show-errors"
      ],
      { stdio: "inherit" }
    );
  };

  // Never publish the game manifests, debug artifacts, secrets or the whole directory.
  for (const file of files) {
    const key = version + "/" + file;
    upload(file, key, "application/octet-stream", "public, max-age=31536000, immutable");
    // Check the bytes players actually receive before switching the public feed.
    const response = await fetch(cdn + "/" + key, { signal: AbortSignal.timeout(120_000) });
    if (!response.ok) throw Error(`CDN HTTP ${response.status} : ${file}`);
    const received = createHash("sha256");
    for await (const chunk of response.body) received.update(chunk);
    const expected = createHash("sha256").update(readFileSync(join(release, file)));
    if (received.digest("hex") !== expected.digest("hex")) throw Error("Paquet CDN invalide : " + file);
  }
  upload("latest.json", "latest.json", "application/json", "no-cache, max-age=0, must-revalidate");
}

switch (process.argv[2]) {
  case "config":
    config();
    break;
  case "verify-macos":
    verifyMac();
    break;
  case "collect":
    collect();
    break;
  case "manifest":
    manifest();
    break;
  case "publish":
    await publish();
    break;
  default:
    throw Error("Utiliser config, verify-macos, collect, manifest ou publish");
}
