# Website (Next.js + shadcn/ui + Framer Motion)

> Not committed (`.gitignore` → `/docs/`).

```bash
cd website-next
npm install
npm run dev      # http://localhost:3000
npm run build
```

Stack: Next.js 14 App Router, Tailwind, shadcn/ui (`components.json`),
Framer Motion, lucide-react.

Add components:

```bash
npx shadcn@latest add dialog dropdown-menu tabs
```

Deploy to Vercel (root `website-next`) or static `out/` with
`output: "export"`.

Docs and demo are expected at `/docs/` and `/demo/` (GitHub Pages).