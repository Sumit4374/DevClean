# 0001 — Local desktop boundary

Use Tauri 2 with Rust and WebKitGTK for a Linux-first desktop app. React and TypeScript render the data locally. Vite bundles assets and fonts. No external service, runtime network dependency, embedded shell or filesystem plugin permissions. The native dialog grants scope, and only Rust can change the list of scan roots. A later CLI can use the library directly. WebKitGTK and the Linux portal are distribution prerequisites.

Use a bounded Rayon pool inside a blocking task. Directory descriptors and Linux openat2 constrain traversal. This requires Linux 5.6+ and a compatible sandbox. Keep directory aggregation separate from detection so the storage total stays independent of rule changes. Expose progress separately from immutable completed results. SQLite makes a completed scan and settings durable across restart. Local paths in snapshots are sensitive. Use a local application data directory, explicit retention and no automatic background scans.

Use the shadcn/ui approach of owning component sources with Tailwind, Base UI primitives, Lucide and local design tokens. Zustand holds transient navigation and review state. TanStack Query manages native reads. ECharts is loaded on demand for storage views.
