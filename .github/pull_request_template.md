## Summary

<!-- What does this change and why? Link related issues. -->

## Checklist

- [ ] `cargo fmt --all -- --check` clean
- [ ] `cargo clippy --workspace --all-targets` clean
- [ ] `cargo test -p zk-api -p zk-core -p zk-store` pass
- [ ] Tests added/updated for behavior changes
- [ ] User-facing text added in all 4 languages (vi/en/zh-CN/zh-TW), if applicable
- [ ] `CHANGELOG.md` Unreleased section updated, if user-visible
- [ ] No real employee/personal data in tests, fixtures or screenshots
- [ ] Layering respected (`zk-core` has no GUI/HTTP/SQL; see docs/architecture.md)
