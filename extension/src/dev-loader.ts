// Development loader: lets `just reload` apply TypeScript changes without logging out.
//
// GNOME Shell imports an extension's `extension.js` once per session and caches the module
// by its URL, so disable/enable keeps running old code. `just install` therefore installs
// this small loader as `extension.js`, and each build in its own folder,
// `builds/<id>/`. On every enable the loader reads the id of the newest build from
// `builds/current` and imports that build's `extension.js`. A new folder means a new URL,
// so the shell's module cache cannot return stale code. See docs/development.md.
//
// Only for local installs from the repository: `just package` ships the extension without
// it, so the zip has the standard layout.

import GLib from 'gi://GLib';

import { Extension } from 'resource:///org/gnome/shell/extensions/extension.js';

interface BuildModule {
  default: new (metadata: Extension['metadata']) => Extension;
}

export default class GStatsDevLoader extends Extension {
  private build: Extension | null = null;
  /** Bumped by every enable() and disable(), so an import that finishes late is dropped. */
  private generation = 0;
  /** The build that ran last in this session, to log only when a new one takes over. */
  private lastId: string | null = null;

  override enable(): void {
    const generation = ++this.generation;
    let id: string;
    try {
      const [, bytes] = GLib.file_get_contents(`${this.path}/builds/current`);
      id = new TextDecoder().decode(bytes).trim();
    } catch (e) {
      console.error('[g-stats] dev loader: no build installed', e);
      return;
    }
    const dir = this.dir.get_child('builds').get_child(id);
    import(dir.get_child('extension.js').get_uri())
      .then((module: BuildModule) => {
        if (generation !== this.generation) {
          return;
        }
        // The build sees its own folder as the extension's folder (daemon binary, icons).
        const build = new module.default({ ...this.metadata, dir, path: dir.get_path() });
        build.enable();
        this.build = build;
        // Logged when a new build takes over (after `just install`); the same build again,
        // as after each unlock, is a debug message.
        if (this.lastId !== null && id !== this.lastId) {
          console.log(`[g-stats] dev loader: running build ${id}`);
        } else {
          console.debug(`[g-stats] dev loader: running build ${id}`);
        }
        this.lastId = id;
      })
      .catch((e: unknown) => console.error(`[g-stats] dev loader: build ${id} failed`, e));
  }

  override disable(): void {
    this.generation++;
    this.build?.disable();
    this.build = null;
  }
}
