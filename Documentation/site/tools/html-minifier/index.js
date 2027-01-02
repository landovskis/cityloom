// Docusaurus and html-webpack-plugin require a CommonJS module. The maintained
// minifier only supports import, and both callers await the result.
exports.minify = async (html, options) => {
  const { minify } = await import("html-minifier");
  return minify(html, options);
};
