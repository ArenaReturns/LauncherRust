// @vitest-environment node
import { expect, test } from "vitest";
import pkg from "../package.json" with { type: "json" };
import { checkBump, checkTags, identity, target } from "./release.mjs";

test("the beta has a distinct OS identity and keeps the configured window options", () => {
  expect(identity(false)).toEqual({ productName: "Arena Returns Launcher" });
  const beta = identity(true);
  expect(beta.productName).toBe("Arena Returns Launcher Beta");
  expect(beta.identifier).toBe("com.arenareturns.launcher2.beta");
  expect(beta.mainBinaryName).toBe("arena-returns-launcher-beta");
  expect(beta.build.features).toContain("beta");
  expect(beta.build.beforeBuildCommand).toContain("--mode beta");
  expect(beta.app.windows[0]).toMatchObject({
    label: "main",
    title: beta.productName,
    decorations: false,
    resizable: true
  });
});

test("production retains the installed updater URL and beta uses a separate path and tag", () => {
  const production = target("production", "4.0.1");
  const beta = target("beta", "4.0.1");
  expect(production.endpoint).toBe("https://launcher.cdn.arenareturns.com/launcher/latest.json");
  expect(beta.endpoint).toBe("https://launcher.cdn.arenareturns.com/launcher/beta/latest.json");
  expect(production.tag).toBe("v4.0.1");
  expect(beta.tag).toBe("v4.0.1-beta");
  expect(production.sources["linux-x86_64"]).toBe("ArenaReturns-4.0.1.AppImage");
  expect(beta.name + ".dmg").toBe("ArenaReturns-Beta-4.0.1.dmg");
  for (const [platform, file] of Object.entries(beta.sources)) {
    expect(file).not.toBe(production.sources[platform]);
  }
  expect(() => target("staging", "4.0.1")).toThrow();
});

test("releases require a strictly newer numeric version within their own channel", () => {
  expect(() => checkBump("4.10.0", "4.9.9")).not.toThrow();
  expect(() => checkBump("4.0.0", "4.0.0")).toThrow();
  expect(() => checkBump("4.9.1", "4.10.0")).toThrow();
  for (const invalid of ["4.0", "4.01.0", "4.0.1-beta", "4.0.65536", undefined]) {
    expect(() => checkBump("4.1.0", invalid)).toThrow();
    expect(() => target("beta", invalid)).toThrow();
  }
});

test("a beta can be promoted once without reusing its tag or blocking production", () => {
  const tag = "v" + pkg.version;
  const beta = tag + "-beta";
  expect(() => checkTags([beta], false)).not.toThrow();
  expect(() => checkTags([tag], true)).not.toThrow();
  expect(() => checkTags([tag, beta], false)).toThrow();
  expect(() => checkTags([tag, beta], true)).toThrow();
});
