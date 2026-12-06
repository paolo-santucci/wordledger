# Development rules

Implement only approved requirements. Keep UI, CLI and MCP adapters free of SQL and financial formulas. Use typed backend requests, explicit capabilities, fail-closed policies, exact decimal arithmetic and transactional writes. Never expose arbitrary SQL or arbitrary filesystem access. Preserve source-independent data recovery. Use synthetic fixtures only; keep private references and credentials outside the repository. Do not invent completed tests: record commands, results and remaining blockers. Keep Italian and English UI strings equivalent. Preserve the future service boundary.

This bootstrap is not the final product specification. Resolve uncertain requirements with the project owner before expanding scope.
