# CityLoom documentation site

The documentation of CityLoom, built with [Docusaurus](https://docusaurus.io/) in English and Canadian French.
The pages are in `docs/` (English) and `i18n/fr-CA/docusaurus-plugin-content-docs/current/` (French). From the
repository root, `just docs` serves the site and `just docs-build` builds both languages.

Use Node.js 22.13 or later and run `just setup-docs` after a lockfile change.
Two local packages keep the documentation build compatible with security updates.

- `tools/html-minifier` lets Docusaurus and webpack load the maintained ESM minifier from CommonJS.
- `tools/domutils` exposes the node predicates that older versions of css-select and cheerio-select
  expect alongside domutils 4. They now live in domhandler.

When updating Docusaurus, check whether its dependencies still need these adapters. Run `npm audit`
from this directory and `just docs-build` from the repository root.
