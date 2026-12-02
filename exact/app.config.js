// EAS configuration for the separate Exact Android preview.
const { app, host } = require("./app.json");
const { version } = require("./package.json");

module.exports = {
  owner: "katayama9000",
  slug: "household-account-book",
  name: app.name,
  version,
  android: { package: host.android.id, versionCode: 2 },
  extra: { eas: { projectId: "018a6711-ac8c-41b8-830c-279089162afa" } },
};
