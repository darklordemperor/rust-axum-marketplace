# Frontend Architecture Guide (`web/`)

This guide helps new developers navigate, maintain, and extend the React + TypeScript + TanStack Query frontend cleanly.

## 1. Feature-First Folder Structure

```text
web/src/
├── App.tsx                     # Top-level shell, auth session, lazy route tabs
├── components/                 # Thin route-level orchestrators (< 250 lines)
│   ├── ProductDetailModal.tsx
│   ├── SellerConsoleView.tsx
│   ├── OrdersAddressesView.tsx
│   └── InfraNotificationsView.tsx
├── features/                   # Domain-owned feature panels (isolated state & queries)
│   ├── product/                # Trust/Specs, Reviews, Q&A, Buyer Tools
│   ├── seller/                 # Analytics, Orders, Catalog Ops, Shop Ops, Dev/Q&A
│   ├── orders/                 # Order History, Addresses, Personal Books, Security
│   └── infra/                  # SRE/PG18 Health, Notifications Inbox, Outbox Stream
├── shared/
│   └── ui/                     # Reusable UI primitives (SectionCard, StatBadge, EmptyState)
└── lib/
    ├── api.ts                  # Typed fetch wrapper (apiRequest<T>)
    ├── queryKeys.ts            # Central TanStack Query Key Factory
    ├── toast.ts                # Global toast notifications
    └── urlState.ts             # URL search-param synchronization
```

## 2. Engineering Rules & Conventions

1. **Keep Route Orchestrators Thin (< 250 lines)**:
   - Route-level files in `src/components/` only coordinate layout, sub-tabs, and top-level props.
   - All domain queries, mutations, and form `useState` live inside dedicated panels in `src/features/<domain>/` so typing in one form never re-renders unrelated sections.
2. **Always Use `queryKeys` (`src/lib/queryKeys.ts`)**:
   - Never hardcode raw query key arrays in components. Add new keys to `queryKeys` so `queryClient.invalidateQueries()` stays typo-proof across modules.
3. **Reuse Shared UI Primitives (`src/shared/ui/`)**:
   - Use `<SectionCard>`, `<StatBadge>`, and `<EmptyState>` instead of repeating panel chrome and badge Tailwind strings.
4. **Adding a New Feature**:
   - Add its query key(s) to `src/lib/queryKeys.ts`.
   - Create a focused panel under `src/features/<domain>/MyFeaturePanel.tsx` (< 300 lines).
   - Mount it inside the relevant route orchestrator or sub-tab.
   - Verify with `npm run lint`, `npx vitest run`, and `npm run build`.
