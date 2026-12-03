![Laravel Rust CNPJ](banners/laravel-rust-cnpj.png)

# Laravel Rust CNPJ

[![Release](https://img.shields.io/github/v/release/jeffersongoncalves/laravel-rust-cnpj?style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-cnpj/releases)
[![Tests](https://img.shields.io/github/actions/workflow/status/jeffersongoncalves/laravel-rust-cnpj/tests.yml?branch=main&label=tests&style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-cnpj/actions/workflows/tests.yml)
[![License](https://img.shields.io/github/license/jeffersongoncalves/laravel-rust-cnpj?style=flat-square)](LICENSE.md)

Brazilian CNPJ (company ID) tools for [Laravel for Rust](https://laravel.com/rust):

- validation of both the numeric format and the alphanumeric one that starts in July 2026;
- formatting;
- company lookup through [Minha Receita](https://minhareceita.org), with caching.

Built on the framework's HTTP client — `laravel::http::client::fake()` works in your tests.

Rust port of [jeffersongoncalves/laravel-cnpj](https://github.com/jeffersongoncalves/laravel-cnpj). The PHP package keeps companies in a `cnpj` table; this crate caches them in process memory.

> Laravel for Rust is in beta (0.x). This crate follows it and may break with it until 1.0.

## Installation

```toml
[dependencies]
laravel-rust-cnpj = { git = "https://github.com/jeffersongoncalves/laravel-rust-cnpj" }
```

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(laravel_rust_cnpj::CnpjServiceProvider);
    })
```

## Configuration

| Env | Default | Meaning |
|---|---|---|
| `CNPJ_URL` | `https://minhareceita.org` | Any Minha Receita-compatible server (self-hostable) |
| `CNPJ_TIMEOUT` | `10` | Seconds |
| `CNPJ_CACHE_TTL` | — | Seconds; unset = cached for the life of the process |

## Usage

```rust
use laravel::container::Inject;
use laravel_rust_cnpj::{Cnpj, format, is_valid, sanitize};

assert!(is_valid("11.222.333/0001-81"));
assert!(is_valid("12.ABC.345/01DE-35"));             // alphanumeric (2026)
assert_eq!(sanitize("11.222.333/0001-81").as_deref(), Some("11222333000181"));
assert_eq!(format("11222333000181"), "11.222.333/0001-81");

async fn company(cnpj: Inject<Cnpj>) {
    let company = cnpj.find("11.222.333/0001-81").await;
    if company.found() {
        // razao_social, nome_fantasia, uf, municipio, situacao_cadastral, data (full payload)
    }
}
```

How validation works:

- punctuation is ignored and numeric input is left-padded to 14 digits;
- the base may contain letters, which count as their ASCII value minus 48;
- both check digits are verified, and values made of one repeated character are rejected.

## Testing

```bash
cargo test
```

## License

The MIT License (MIT). See [LICENSE](LICENSE.md).
