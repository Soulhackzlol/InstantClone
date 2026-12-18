// Builds the two install files for the InstantClone deck plugin:
//   dist/com.s1moscs.instantclone.streamDeckPlugin  Elgato Stream Deck
//   dist/com.s1moscs.instantclone.sdPlugin          Ajazz / Mirabox Stream Dock
// Double-click either to install. Both are named after the plugin's UUID:
// Stream Dock only installs a file named that way (as its store's files
// are), and Elgato's own packer names them so too.
// Both are zips holding the plugin folder. Stream Dock gets the manifest
// values its own Node 20 plugins use: SDK 1 and Stream Dock 3.10.188.226,
// the first version that bundles Node 20.
//
// Run: node streamdeck/pack.mjs   (needs tar, built into Windows 10 and later)
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const PLUGIN = 'com.s1moscs.instantclone.sdPlugin';
const STREAM_DOCK = { SDKVersion: 1, MinimumVersion: '3.10.188.226' };
// Windows' own bsdtar writes zips; Git Bash's GNU tar would come first on
// PATH and can't (it also reads "F:" as a remote host).
const TAR = process.platform === 'win32' ? path.join(process.env.SystemRoot, 'System32', 'tar.exe') : 'tar';

const here = path.dirname(fileURLToPath(import.meta.url));
const source = path.join(here, PLUGIN);
const dist = path.join(here, 'dist');
const stage = path.join(dist, 'stage');

/** Copy the plugin into the stage, let `editManifest` adjust it, zip it as `file`. */
function buildPackage(file, editManifest) {
  const folder = path.join(stage, PLUGIN);
  fs.rmSync(folder, { recursive: true, force: true });
  fs.cpSync(source, folder, { recursive: true });
  const manifestPath = path.join(folder, 'manifest.json');
  const manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
  editManifest(manifest);
  fs.writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`);
  // bsdtar writes forward-slash paths, which both apps (and macOS) read.
  execFileSync(TAR, ['-a', '-c', '-f', `${file}.zip`, '-C', 'stage', PLUGIN], { cwd: dist });
  fs.renameSync(path.join(dist, `${file}.zip`), path.join(dist, file));
  console.log(`built dist/${file}`);
}

fs.rmSync(dist, { recursive: true, force: true });
fs.mkdirSync(stage, { recursive: true });
buildPackage(PLUGIN.replace(/\.sdPlugin$/, '.streamDeckPlugin'), () => {});
buildPackage(PLUGIN, (manifest) => {
  manifest.SDKVersion = STREAM_DOCK.SDKVersion;
  manifest.Software = { MinimumVersion: STREAM_DOCK.MinimumVersion };
});
fs.rmSync(stage, { recursive: true, force: true });
