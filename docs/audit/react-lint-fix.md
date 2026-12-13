# React lint build fix

- The color wheel memoizes its selection callback without listing the two setters flagged by React Compiler.
- Payments already resets the page when filters or workspace change. A separate effect clamps stale offsets after a settled, non-placeholder list response; preserve that behavior without a synchronous effect update.
- Existing color picker and payments tests exercise related behavior. No database, IPC, or feature-status changes are needed.
