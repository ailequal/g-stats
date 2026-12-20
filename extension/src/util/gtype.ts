// GType names for the extension's GObject classes.
//
// A GType name can be registered only once per process. A normal install loads the
// extension's modules once per session, so plain names such as `GStatsIndicator` are enough.
// With `just install`, the development loader (dev-loader.ts) imports every new build from
// its own `builds/<id>/` folder into the same shell process, where the previous build's
// classes are still registered: the names then carry the build id. No `gi://` imports, so
// this is unit-tested under Node.

/** Build id from a module URL inside `…/builds/<id>/…`, or `null` for a normal install. */
export function buildIdOf(moduleUrl: string): string | null {
  return /\/builds\/([^/]+)\//.exec(moduleUrl)?.[1] ?? null;
}

/** The GType name for a class: `GStats<name>`, plus `_<build id>` in a reloadable install. */
export function gtypeNameFor(name: string, moduleUrl: string): string {
  const build = buildIdOf(moduleUrl);
  // GType names allow letters, digits and `_-+`; the ids are digits and dashes already.
  return build === null ? `GStats${name}` : `GStats${name}_${build.replace(/[^\w+-]/g, '_')}`;
}

/** The GType name for a class of this build. */
export function gtypeName(name: string): string {
  return gtypeNameFor(name, import.meta.url);
}
