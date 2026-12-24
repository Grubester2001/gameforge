# Changelog

All notable changes to this project are documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Cargo workspace with the `gameforge` app crate and the `gameforge_core` engine crate.
- A window that shows the app name and version, built with eframe 0.38.
- Application icon: embedded in the Windows executable, and set as the window icon on all platforms.
- `egui_kittest` tests for the window contents and window options.
- CI: format, Clippy and tests on Windows x86-64, Linux x86-64 and Linux ARM64.
- README, CHANGELOG and dual MIT / Apache-2.0 license.
