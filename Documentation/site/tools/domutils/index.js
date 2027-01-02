// Older css-select and cheerio-select expect the node predicates that
// domutils 4 moved to domhandler.
export * from "domutils-current";
export { isTag, isText, isComment, isCDATA, isDocument, hasChildren } from "domhandler";
