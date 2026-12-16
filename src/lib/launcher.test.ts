import { expect, it } from "vitest";
import { parseStreams } from "./launcher";

const stream = { user_login: "arena", user_name: "Arena", title: "Combat", viewer_count: 7 };

it("distingue un flux Twitch vide d’une réponse inutilisable", () => {
  expect(parseStreams(null)).toEqual([]);
  expect(parseStreams([])).toEqual([]);
  for (const invalid of [undefined, {}, [null], [{ ...stream, viewer_count: "7" }]]) {
    expect(() => parseStreams(invalid)).toThrow();
  }
});

it("compte chaque chaîne valide une fois et trie les directs par audience", () => {
  const channels = parseStreams([
    stream,
    { ...stream, user_login: "Arena" },
    { ...stream, user_login: "bad/path" },
    { ...stream, user_login: "bad", title: {} },
    { ...stream, user_login: "deux", viewer_count: 8, language: {} }
  ]);
  expect(channels.map((s) => s.user_login)).toEqual(["deux", "arena"]);
  expect(channels[0].language).toBeUndefined();
});
