# Writing efficient Rust apps

Use this standard for hosts built with Vampir and for toolkit implementation changes. It complements [App recipes](app-recipes.md), [Hosting](hosting.md) and [Writing a control](writing-a-control.md). Prefer clear, safe Rust with explicit ownership and predictable work. Correctness and measured responsiveness matter more than the appearance of clever optimization. Check APIs against the pinned dependencies and the crate's declared Rust version; do not copy APIs from a newer compiler or GPUI checkout without checking compatibility.

## Choose ownership deliberately

Start with one owner for application data and borrow it for synchronous reads. Take `&str` or `&[T]` when a function only needs to inspect text or a sequence; take ownership when it stores or consumes the value. Return owned data when it must outlive the input. Small `Copy` values such as `Palette` stay passed by value in the public control functions; private helpers that only read it take `&Palette` to avoid copying it for every call. Do not make interfaces harder to use by insisting that every argument be borrowed.

A borrow-checker error is a reason to examine lifetimes and ownership, not to clone the entire model. Shorten a borrow, split an operation into read and update phases, or capture an item ID and resolve it when the callback runs. A callback that outlives render cannot borrow temporary render data. Capture the smallest owned data it actually needs, and define what happens if the item has disappeared by activation time. Use a deliberate snapshot when consistency requires one.

| Need | Preferred approach |
|---|---|
| Inspect existing data now | Borrow the owner; avoid `to_owned()`, `to_vec()` and `collect()` merely to iterate. |
| Transfer a value | Move it; use `Option::take` or `mem::take` when emptying the source matches the intended state transition. |
| Keep UI text across callbacks or frames | Reuse `SharedString` where the GPUI API accepts it. `TextInput::shared_text()` avoids the owned text copy made by `text()`. |
| Share one UI-thread value among owners | Use existing GPUI entity ownership or `Rc` when sharing is actually needed. Cloning an `Rc` shares its allocation; it does not copy its contents. |
| Share across threads | Use owned messages or immutable snapshots; use `Arc` when shared ownership is necessary. `Arc` alone does not make mutable contents thread-safe. |
| Mutate the model | Prefer a normal mutable borrow or the existing GPUI entity update path. Add `RefCell` or a lock only when the ownership model needs it. |

Do not wrap the entire app in `Arc<Mutex<_>>` to avoid designing state ownership. Keep lock and `RefCell` borrow scopes short, and release them before callbacks or potentially reentrant code. Do not hold blocking lock guards across `.await`. Use weak references for back-links and listeners that should not keep their owner alive; check for reference cycles. Keep necessary tasks and subscriptions with their owner, and choose their cancellation and cleanup behaviour explicitly rather than detaching everything.

The Rust book explains [ownership and moves](https://doc.rust-lang.org/book/ch04-01-what-is-ownership.html); the standard library documents [single-threaded `Rc` ownership and cycles](https://doc.rust-lang.org/std/rc/index.html) and [`Arc` thread-safety requirements](https://doc.rust-lang.org/std/sync/struct.Arc.html). Shared ownership has a cost and a purpose; neither cloning everything nor banning every clone is a useful rule.

## Keep rendering proportional to visible work

Render builds elements from the current model and performs the toolkit's required interaction and animation bookkeeping. It must not read files, parse documents, start jobs, rebuild application data or save settings. Keep `TextInput` entities and scroll handles on the host rather than recreating them per frame. Compute expensive derived data when its inputs change, then render the result. For example, cache a filtered order by both query and source revision, not just query; invalidation is part of the design.

Avoid copying complete menus, documents or row models into each event closure. Avoid normalizing a query, formatting an invariant label or sorting the same collection for every row or animation frame. Borrow while filtering and materialize the owned result at the boundary that requires it. Build `ControlState` tags from tuples as described in [Hosting › Ids](hosting.md#ids), and derive per-part `ElementId`s with `Tag::new(...).element_id()` rather than allocating `format!` strings or `ElementId::NamedChild(Arc::new(...), ...)` on every render. Do not compute or collect data before an early return that ignores it, collect an iterator only for a `debug_assert_eq!`, or return values from render helpers that every caller discards.

A scroll container clips content; clipping alone does not establish virtualization. For large collections, use a verified GPUI virtual-list facility or an appropriate visible-range strategy instead of constructing every row every frame. Check the pinned API and preserve stable identities, navigation and selection across off-screen rows. Apply this where the expected collection size warrants it; a short settings form needs no custom virtualization system.

Notify views after meaningful state changes. Request animation frames only while work actually needs them, following [Hosting › Request frames for animations](hosting.md#request-frames-for-animations). Do not add an always-running timer to keep an ordinary app refreshed. A settled window should not keep rebuilding unchanged content because an obsolete task or spinner remains active.

## Choose algorithms before micro-optimizations

Use a `Vec` for ordered contiguous data by default, a map for keyed lookup when warranted, and a set for repeated membership checks. Do not turn a small one-off scan into an elaborate index without a reason. Avoid nested full scans for each row in a large collection; build a reusable index when the workload justifies it and keep it consistent with the source. Preserve user-visible ordering and sort tie behaviour when changing algorithms.

Do not collect an iterator solely to loop over it once. Reserve realistic capacity when output size is known; reuse scratch storage in repeated expensive operations when ownership remains simple. `Vec::clear()` retains capacity, which helps reuse but can also retain a large peak allocation. Release or replace unusually large buffers at appropriate lifecycle boundaries; do not call `shrink_to_fit()` on every frame. See [`Vec` capacity and allocation guarantees](https://doc.rust-lang.org/std/vec/struct.Vec.html#capacity-and-reallocation).

Bound caches, undo history, logs, queued jobs and retained previews according to the app's expected use. Large file operations may need buffered or streaming processing rather than several whole-file copies. Account for decoded image dimensions and thumbnail sizes, not just compressed file bytes. Define when documents, images, cache entries and task results are released. A cache that skips computation while retaining every document ever opened is not a complete optimization.

## Keep background work controlled

Move blocking I/O and expensive CPU work to the appropriate executor supported by the pinned GPUI version. Declaring a function `async` does not make synchronous work inside it nonblocking. Never block the UI thread waiting for a worker to finish, and do not share UI-thread entities with a worker by bypassing `Send` requirements. Send the minimal input or snapshot and apply the result through the supported UI update path.

Bound concurrency and queued work. Supersede or cancel obsolete search and preview requests, and verify an input revision or request identity before applying the result. Cancellation of a task handle does not necessarily interrupt an underlying blocking operation: choose cooperative cancellation or discard obsolete output where appropriate. Throttle progress updates when needed so a worker does not flood the UI with notifications. Surface job errors and clean up resources on success, failure and closure.

## Write maintainable, safe Rust

Model mutually exclusive states with enums when separate booleans allow impossible combinations. Use `Option` for genuine absence and `Result` for fallible work; keep errors informative enough for the caller to recover. Do not hide errors with `.ok()` or a default success value. Reserve `unwrap` and `expect` for established invariants with a clear reason, rather than ordinary user input or I/O failure — and prefer pattern matching such as `Option::filter` or `if let` when it eliminates the `expect` outright. Keep validation and transformations testable outside render.

Treat text as UTF-8: byte offsets must remain valid boundaries, and cursor or deletion behaviour may need grapheme boundaries rather than bytes or scalar values. Reuse the toolkit's text editing and existing `unicode-segmentation` dependency. Use checked conversions and checked arithmetic where external sizes or offsets could overflow; avoid truncating casts for data lengths. Use RAII for owned resources and explicit wrappers for native handles so cleanup is not limited to the success path.

Fix warnings and code smells at their source instead of suppressing them with `#[allow(...)]`. Remove stale `#[allow(...)]` attributes after refactoring signatures, group parameters of internal helpers into small private structs rather than silencing `clippy::too_many_arguments`, use a type alias rather than silencing `clippy::type_complexity`, and prefix genuinely unused parameters with `_` instead of `#[allow(unused_variables)]`. Avoid eager allocations inside `map_or` (use `map_or_else` or `if let`), prefer `map_or` over `map(...).unwrap_or(...)`, drop redundant `.clone()` calls, and remove orphaned or uncompiled files rather than leaving them in `src/`.

Keep generics and concrete types where they fit the library's conventions. Do not add trait objects, extra boxes, global state or layers merely to make a local borrow compile. Equally, do not replace useful abstractions with unsafe code, custom allocators, manual pointer management or `get_unchecked` on an assumed speed benefit. Every `unsafe` block and `unsafe impl` must carry a `// SAFETY:` comment explaining the invariants its callers and lifetimes uphold; a small unsafe block alone does not establish soundness. See [the Rustonomicon on unsafe invariants](https://doc.rust-lang.org/nomicon/working-with-unsafe.html).

## Verify performance claims

First identify the expected data sizes and the symptom: startup time, typing latency, scrolling, operation throughput, peak memory or idle CPU. Profile or measure the suspected path with a representative workload. Compare before and after under the same optimized build settings, with inputs prepared outside the timed operation where appropriate. Separate compilation and warmup from execution, and retain correctness checks when changing an algorithm.

Report what was actually measured: workload, build profile, environment, repeated timings and relevant memory metric. Allocation count, cumulative allocated bytes, retained heap and peak process memory describe different things. A preparation microbenchmark does not establish whole-app FPS or input latency. Include empty, typical and demanding inputs and a failure or unmatched case when relevant. Prefer a simple improvement supported by evidence over speculative caching or complexity.

[Ownership benchmarks](ownership-benchmarks.md) shows concrete changes in this repository and documents the measurement limits. Use it as an example of method, not a speed guarantee for other apps. For a substantial performance-sensitive change, check the real app while working, after settling, and after repeated open/close or operation cycles; look for retained state and background work that should have ended. Run the repository's required formatting, Clippy and test checks, and add meaningful logic or regression tests appropriate to the change. Documentation-only changes need link and content checks rather than an app benchmark.
