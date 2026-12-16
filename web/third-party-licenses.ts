// Writes `third-party-licenses.txt` into the client build: the licence of every npm package
// whose code ends up in the PWA bundle. The release workflow adds it to
// THIRD-PARTY-LICENSES.txt next to the binary (scripts/third-party-licenses.sh).
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { dirname, join, sep } from 'node:path';
import type { Plugin } from 'vite';

interface Package {
	name: string;
	version: string;
	license: string;
	homepage?: string;
	texts: string[];
}

const LICENCE_FILE = /^(licen[cs]e|copying|notice)(\.|-|$)/i;

/** The folder of the package that contains `file`, if it lives in node_modules. */
function packageRoot(file: string): string | undefined {
	const clean = file.replace(/^\0+/, '').split('?')[0];
	if (!clean.includes(`${sep}node_modules${sep}`) && !clean.includes('/node_modules/'))
		return undefined;
	let dir = dirname(clean);
	while (dir !== dirname(dir)) {
		const manifest = join(dir, 'package.json');
		if (existsSync(manifest)) {
			const pkg = JSON.parse(readFileSync(manifest, 'utf8')) as { name?: string };
			// Some packages put a package.json without a name in subfolders (e.g. "type": "module").
			if (pkg.name) return dir;
		}
		dir = dirname(dir);
	}
	return undefined;
}

function readPackage(root: string): Package {
	const pkg = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8')) as {
		name: string;
		version: string;
		license?: string | { type?: string };
		homepage?: string;
		repository?: string | { url?: string };
	};
	const license = typeof pkg.license === 'string' ? pkg.license : (pkg.license?.type ?? 'UNKNOWN');
	const repo = typeof pkg.repository === 'string' ? pkg.repository : pkg.repository?.url;
	const texts = readdirSync(root)
		.filter((f) => LICENCE_FILE.test(f))
		.sort()
		.map((f) => readFileSync(join(root, f), 'utf8').trim());
	return { name: pkg.name, version: pkg.version, license, homepage: pkg.homepage ?? repo, texts };
}

export function render(packages: Package[]): string {
	const out = [
		'Third-party software in the Auxiox web app',
		'==========================================',
		''
	];
	for (const p of packages) {
		out.push('-'.repeat(78), `${p.name} ${p.version}`, `License: ${p.license}`);
		if (p.homepage) out.push(`Source: ${p.homepage}`);
		out.push('');
		out.push(
			p.texts.length
				? p.texts.join('\n\n')
				: `(No licence file in the package; it declares ${p.license}.)`
		);
		out.push('');
	}
	return out.join('\n');
}

export function thirdPartyLicenses(fileName = 'third-party-licenses.txt'): Plugin {
	return {
		name: 'auxiox-third-party-licenses',
		apply: 'build',
		generateBundle(_options, bundle) {
			// SvelteKit also runs a server build; only the client build is shipped.
			if (this.environment.name !== 'client') return;
			const roots = new Set<string>();
			for (const output of Object.values(bundle)) {
				if (output.type !== 'chunk') continue;
				for (const id of output.moduleIds) {
					const root = packageRoot(id);
					if (root) roots.add(root);
				}
			}
			const packages = [...roots]
				.map(readPackage)
				.filter(
					(p, i, all) => all.findIndex((q) => q.name === p.name && q.version === p.version) === i
				)
				.sort((a, b) => a.name.localeCompare(b.name));
			this.emitFile({ type: 'asset', fileName, source: render(packages) });
		}
	};
}
