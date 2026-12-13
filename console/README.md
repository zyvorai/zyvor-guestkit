# GuestKit console

The web console for `zyvor-api`: sign in, see the vault, inspect and doctor a disk, import disks.
Vite, React 19 and TypeScript. It talks to `/api/v1` and nothing else.

```sh
npm install
npm run dev                 # http://127.0.0.1:5173, proxies /api to $GUESTKIT_API (default http://127.0.0.1:8080)
node dev/mock-api.mjs       # a stand-in API with sample disks, for working without a cluster
npm test && npm run build
```

Navigation lives in `src/lib/nav.ts` and lists only pages that work. Colours, type and motion are tokens in
`src/styles/tokens.css`; dark mode follows the system unless the user picks one. The old single-file UI in
`deploy/ui` stays until this one covers its features.
