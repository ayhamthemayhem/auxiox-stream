# Auxiox web app

The Auxiox PWA: SvelteKit with Svelte 5, built as static files into `build/` and embedded in
the server binary.

```sh
npm install
npm run dev        # http://localhost:5173, proxies /api to the server on 127.0.0.1:8420
npm run build      # then rebuild the server to embed it
npm run lint && npm run check && npm test
```

The API types in `src/lib/api/` are generated from the server: run `scripts/gen-api.sh` from
the repository root. See [docs/development.md](../docs/development.md) for the full workflow.
