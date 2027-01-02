// Exercise the blog plugin's selector engine even when the site has no blog posts.
const { createRequire } = require("node:module");
const { load } = createRequire(require.resolve("@docusaurus/plugin-content-blog"))("cheerio");

const $ = load('<a href="/docs/">Docs</a><a>Label</a>');
if ($("a[href]").text() !== "Docs") throw new Error("The documentation link selector failed");
