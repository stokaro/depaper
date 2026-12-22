// openapi-typescript needs the JavaScript API of TypeScript 5, which
// TypeScript 7 does not have. It gets its own compiler, and everything else
// in this folder uses the current one.
module.exports = {
  hooks: {
    readPackage(manifest) {
      if (manifest.name === 'openapi-typescript') {
        delete manifest.peerDependencies.typescript;
        manifest.dependencies.typescript = '5.9.3';
      }
      return manifest;
    },
  },
};
