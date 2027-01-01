---
name: web-frontend-craft
description: >-
  Builds modern web app code with React 19, Next.js 15/16, Vite, TypeScript, Tailwind CSS, routing, and Core Web Vitals hygiene.
  Use when implementing or refactoring frontend components, client/server boundaries, state, caching, or bundle performance.
  Do NOT use when creating design systems or Figma specs (interface-systems-ux), running live browser E2E audits (live-browser-qa), or building backend APIs and migrations (backend-service-craft).
license: Apache-2.0
metadata:
  layer: "app-dev"
  version: "1.0.0"
  owner: "zeto-core"
---

# Frontend Development

## Non-Negotiable Guardrails (Compaction-Safe Top Block)

1. **Never** mark a `'use client'` component `async` or slap `'use client'` onto an entire Server page (because React 19 triggers error #482 and infinite duplicate fetches that `tsc` and `next build` do not catch); **instead** keep pages as Server Components and isolate only interactive leaves in small `'use client'` files.
2. **Never** read Next.js 15+ `params`/`searchParams` synchronously or emit deprecated React 18 `useFormState` (because Next.js 15+ request APIs are async and React 19 replaced `useFormState`); **instead** `await` request APIs and use `useActionState`.
3. **Never** call `Date.now()`, `Math.random()`, or browser-only globals like `window` during initial render (because server HTML mismatches client render under React 19 hydration); **instead** defer client-only values into `useEffect` or pass deterministic server props.
4. **Never** mutate server state in Server Actions without refreshing affected caches (because Next.js RSC trees stay stale after writes); **instead** call `revalidatePath()` or `revalidateTag()` (or invalidate query caches) right after mutations.
5. **Never** pass a fresh uncached `fetch()` Promise created inside a Client Component directly into React 19 `use()` (because per-render Promises suspend infinitely); **instead** pass a server-created or memoized/cached Promise.
6. **Never** ship un-dimensioned media/charts or monolithic client bundles (because layout jumps spike CLS and giant hydration trees degrade INP); **instead** reserve explicit dimensions, split client islands, and lazy-load heavy editors or charting libs.

## Routing Boundaries

- **Use when**: Writing or modifying React 19, Next.js 15/16+, Vite, TypeScript, CSS/Tailwind, client/server state, routing, and Core Web Vitals code.
- **Do NOT use when**: Defining visual direction, tokens, or Figma handoffs (`interface-systems-ux`), running headless browser E2E checks (`live-browser-qa`), or writing backend services/DB schemas (`backend-service-craft`).

## Workflow

1. **Inspect Versions & Config**: Read `package.json`, `tsconfig.json`, bundler, and lint configs to confirm exact React/Next/Vite/Tailwind versions.
2. **Map Boundaries**: Separate Server vs. Client components, data fetching, and cache revalidation paths.
3. **Implement Semantically**: Build typed components using existing design tokens and accessible HTML landmarks/controls.
4. **Run Static & Build Checks**: Execute `tsc --noEmit`, linter (ESLint/Biome), unit tests, and production build (`vite build`/`next build`).
5. **Verify Runtime Cleanliness**: Confirm zero hydration warnings, console errors, or duplicate request loops on preview/dev server (or hand off to `live-browser-qa`).

## Mandatory Verification Gate

Do not declare completion until all checks below pass with observed output:

- [ ] `tsc --noEmit` and project linter exit `0`.
- [ ] Production build (`vite build` or `next build`) succeeds without oversized-chunk or build errors.
- [ ] Zero React hydration warnings or `#482` console errors observed on runtime check.

## Tool Coverage

- **Free**: React 19, Next.js 15/16, Vite, TypeScript, Tailwind CSS, TanStack Router/Query, Vitest, Biome/ESLint, Lighthouse.
- **Commercial**: Vercel Pro, Netlify, Turborepo Remote Cache, Chromatic.
