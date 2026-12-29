import type { SidebarsConfig } from "@docusaurus/plugin-content-docs";

// This runs in Node.js - Don't use client-side code here (browser APIs, JSX...)

const sidebars: SidebarsConfig = {
  userGuideSidebar: [
    "user-guide/intro",
    "user-guide/map",
    "user-guide/street",
    "user-guide/junction",
    "user-guide/projects",
    "user-guide/sharing",
    "user-guide/issues",
  ],
  softwareSidebar: [
    "software/overview",
    "software/getting-started",
    "software/project-layout",
    "software/coding-style",
    {
      type: "category",
      label: "Architecture",
      items: [
        "software/architecture/index",
        "software/architecture/c4",
        "software/architecture/runtime",
        "software/architecture/street-import",
        "software/architecture/transit-facts",
        "software/architecture/data-model-projects",
        "software/architecture/data-model-streets-junctions",
        "software/architecture/data-model-server",
      ],
    },
    {
      type: "category",
      label: "Testing",
      items: [
        "software/testing/index",
        "software/testing/levels",
        "software/testing/test-data",
        "software/testing/quality-attributes",
        "software/testing/when-tests-run",
        "software/testing/test-inventory",
        "software/testing/coverage-matrix",
      ],
    },
  ],
};

export default sidebars;
