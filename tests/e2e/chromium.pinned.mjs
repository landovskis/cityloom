// The Chromium version MODULE.bazel pins, for the two tests of it.
import { readFileSync } from "node:fs";

export const pinnedChromiumVersion = () =>
  /^CHROMIUM_VERSION = "(.+)"$/m.exec(readFileSync("MODULE.bazel", "utf8"))?.[1];
