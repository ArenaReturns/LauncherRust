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
function required(key) {
  const value = process.env[key]?.trim();
  if (!value) throw Error("Missing " + key);
  return value;
}

function readJson(file) {
  return JSON.parse(readFileSync(file, "utf8"));
}

function parts(value) {
  if (typeof value !== "string" || !/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(value))
    throw Error("Expected an X.Y.Z version, got " + value);
  const numbers = value.split(".").map(Number);
  if (numbers.some((n) => n > 65535)) throw Error("Version exceeds Windows limits");
  return numbers;
}

export function target(channel, value) {
  parts(value);
  if (!["production", "beta"].includes(channel)) throw Error("Invalid channel: " + channel);
  const beta = channel === "beta";
  const prefix = beta ? "launcher/beta" : "launcher";
  const cdn = "https://launcher.cdn.arenareturns.com/" + prefix;
  const name = (beta ? "ArenaReturns-Beta-" : "ArenaReturns-") + value;
  return {
    beta,
    prefix,
    cdn,
    name,
    endpoint: cdn + "/latest.json",
    tag: "v" + value + (beta ? "-beta" : ""),
    sources: {
      "windows-x86_64": name + "-Setup.exe",
      "linux-x86_64": name + ".AppImage",
      "darwin-x86_64": name + ".app.tar.gz",
      "darwin-aarch64": name + ".app.tar.gz"
    }
  };
}

export function checkBump(next, previous) {
  const a = parts(next);
  const b = parts(previous);
  const i = a.findIndex((n, index) => n !== b[index]);
  if (i < 0 || a[i] < b[i]) throw Error(`Bump package.json above ${previous} (got ${next})`);
}

function checkVersions() {
  const lock = readJson("package-lock.json");
  if (lock.version !== version || lock.packages[""].version !== version)
    throw Error("package-lock.json is out of sync with package.json");
  const metadata = JSON.parse(
    execFileSync("cargo", ["metadata", "--locked", "--format-version", "1", "--no-deps"], {
      cwd: "src-tauri",
      encoding: "utf8"
    })
  );
  if (metadata.packages.find((p) => p.name === pkg.name)?.version !== version)
    throw Error("Match the version in src-tauri/Cargo.toml to package.json.");
}

export function checkTags(tags, beta) {
  for (const tag of tags) {
    const match = /^v(\d+\.\d+\.\d+)(-beta)?$/.exec(tag);
    if (match && Boolean(match[2]) === beta) checkBump(version, match[1]);
  }
}

async function preflight(destination) {
  checkVersions();
  const repo = required("GITHUB_REPOSITORY");
  // Include tags without releases and drafts without tags.
  for (const [resource, field] of [
    ["tags", "name"],
    ["releases", "tag_name"]
  ]) {
    const output = execFileSync(
      "gh",
      ["api", "--paginate", `repos/${repo}/${resource}?per_page=100`, "--jq", ".[]." + field],
      { encoding: "utf8" }
    );
    checkTags(output.split(/\r?\n/), destination.beta);
  }
  const response = await fetch(destination.endpoint, {
    cache: "no-store",
    redirect: "error",
    signal: AbortSignal.timeout(15_000)
  });
  if (response.ok) checkBump(version, (await response.json()).version);
  else if (response.status !== 404) throw Error("Cannot read update feed: HTTP " + response.status);
  console.log(`Version check passed for ${destination.tag} for ${destination.endpoint}`);
}

export function identity(beta) {
  if (!beta) return { productName: configFile.productName };
  const productName = configFile.productName + " Beta";
  return {
    productName,
    identifier: configFile.identifier + ".beta",
    mainBinaryName: pkg.name + "-beta",
    build: { features: ["beta"], beforeBuildCommand: "npm run build -- --mode beta" },
    // Tauri replaces arrays when merging a config overlay.
    app: { windows: configFile.app.windows.map((window) => ({ ...window, title: productName })) }
  };
}

function config({ endpoint, beta }) {
  checkVersions();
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
      ...identity(beta),
      bundle,
      plugins: { updater: { ...configFile.plugins.updater, endpoints: [endpoint], pubkey } }
    })
  );
}

export function verifyMac(beta = false) {
  const app = join(bundleDir, "macos", identity(beta).productName + ".app");
  const executable = execFileSync(
    "/usr/libexec/PlistBuddy",
    ["-c", "Print :CFBundleExecutable", join(app, "Contents/Info.plist")],
    { encoding: "utf8" }
  ).trim();
  execFileSync("lipo", [join(app, "Contents/MacOS", executable), "-verify_arch", "arm64", "x86_64"]);
  execFileSync("codesign", ["--verify", "--all-architectures", "--deep", "--strict", app]);
}

function collect({ beta, name, sources }) {
  mkdirSync(release, { recursive: true });
  function take(dir, suffix, filename, signed = true) {
    const matches = readdirSync(join(bundleDir, dir)).filter((p) => p.endsWith(suffix));
    if (matches.length !== 1) throw Error("Missing or ambiguous package: " + suffix);
    const file = join(bundleDir, dir, matches[0]);
    copyFileSync(file, join(release, filename));
    if (signed) copyFileSync(file + ".sig", join(release, filename + ".sig"));
  }
  if (mac) {
    verifyMac(beta);
    take("dmg", ".dmg", name + ".dmg", false);
    take("macos", ".app.tar.gz", sources["darwin-aarch64"]);
  } else if (process.platform === "linux") take("appimage", ".AppImage", sources["linux-x86_64"]);
  else take("nsis", "-setup.exe", sources["windows-x86_64"]);
}

function manifest({ cdn, name, sources }) {
  const files = [...new Set(Object.values(sources)), name + ".dmg"];
  const assets = [...files, "latest.json"];
  const platforms = {};
  const publicKey = Buffer.from(required("TAURI_SIGNING_PUBLIC_KEY"), "base64");
  writeFileSync(join(release, "updater.pub"), publicKey);
  for (const file of files) {
    const path = join(release, file);
    const stat = statSync(path);
    if (!stat.isFile() || !stat.size) throw Error("Empty package: " + file);
    if (file.endsWith(".dmg")) continue;

    const signature = readFileSync(path + ".sig", "utf8").trim();
    const decoded = Buffer.from(signature, "base64").toString("utf8");
    writeFileSync(join(release, "updater.minisig"), decoded);
    execFileSync(
      "minisign",
      ["-Vm", path, "-p", join(release, "updater.pub"), "-x", join(release, "updater.minisig")],
      { stdio: "inherit" }
    );
    const comment = decoded.split(/\r?\n/)[2];
    if (!comment?.split("\t").includes("version:" + version))
      throw Error("Incorrect signed version: " + file);
    assets.push(file + ".sig");
    for (const [platform, source] of Object.entries(sources)) {
      if (source === file) platforms[platform] = { signature, url: `${cdn}/${version}/${file}` };
    }
  }
  writeFileSync(join(release, "latest.json"), JSON.stringify({ version, platforms }, null, 2));
  return { files, assets };
}

async function publish(destination) {
  const { tag, beta, prefix, cdn } = destination;
  const { files, assets } = manifest(destination);
  const bucket = required("S3_BUCKET");
  const origin = required("S3_ENDPOINT");
  if (new URL(origin).protocol !== "https:") throw Error("S3_ENDPOINT must use HTTPS");
  const sha = required("GITHUB_SHA");
  const aws = (...args) =>
    execFileSync("aws", ["--endpoint-url", origin, ...args], { encoding: "utf8" });
  const feed = ["--bucket", bucket, "--key", prefix + "/latest.json"];

  // The CDN can cache a previous version. Use the origin's ETag for the final conditional write.
  let condition;
  try {
    const { ETag } = JSON.parse(aws("s3api", "get-object", ...feed, join(release, "previous.json")));
    checkBump(version, readJson(join(release, "previous.json")).version);
    condition = ["--if-match", ETag];
  } catch (error) {
    if (!error.stderr?.includes("(NoSuchKey)")) throw error;
    condition = ["--if-none-match", "*"];
  }

  for (const file of files) {
    const key = version + "/" + file;
    const path = join(release, file);
    aws(
      "s3",
      "cp",
      path,
      `s3://${bucket}/${prefix}/${key}`,
      "--content-type",
      "application/octet-stream",
      "--cache-control",
      "public, max-age=31536000, immutable",
      "--only-show-errors"
    );
    const response = await fetch(cdn + "/" + key, { signal: AbortSignal.timeout(120_000) });
    if (!response.ok) throw Error(`CDN HTTP ${response.status}: ${file}`);
    const received = createHash("sha256");
    for await (const chunk of response.body) received.update(chunk);
    const expected = createHash("sha256").update(readFileSync(path));
    if (received.digest("hex") !== expected.digest("hex")) throw Error("CDN checksum mismatch: " + file);
  }

  // Keep the release in draft until every platform is available and the feed has switched.
  const gh = (...args) => execFileSync("gh", ["release", ...args], { stdio: "inherit" });
  gh(
    "create",
    tag,
    "--target",
    sha,
    "--draft",
    "--generate-notes",
    ...(beta ? ["--prerelease"] : []),
    ...assets.map((file) => join(release, file))
  );
  aws(
    "s3api",
    "put-object",
    ...feed,
    ...condition,
    "--body",
    join(release, "latest.json"),
    "--content-type",
    "application/json",
    "--cache-control",
    "no-cache, max-age=0, must-revalidate"
  );
  gh("edit", tag, "--draft=false", beta ? "--latest=false" : "--latest");
}

if (import.meta.main) {
  const command = process.argv[2];
  if (command === "verify-macos") verifyMac();
  else {
    const destination = target(required("LAUNCHER_CHANNEL"), version);
    if (command === "collect") collect(destination);
    else if (command === "config") config(destination);
    else if (command === "preflight" || command === "publish") {
      await preflight(destination);
      if (command === "publish") await publish(destination);
    } else throw Error("Unknown release command");
  }
}
