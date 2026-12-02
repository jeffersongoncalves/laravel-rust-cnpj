use laravel::Application;
use laravel::config::Env;
use laravel::http::client;
use laravel_rust_cnpj::{Cnpj, format, is_valid, sanitize};
use serde_json::json;

#[test]
fn validates_numeric_and_alphanumeric() {
    assert_eq!(
        sanitize("11.222.333/0001-81").as_deref(),
        Some("11222333000181")
    );
    assert!(is_valid("11222333000181"));
    assert!(!is_valid("11222333000182"), "wrong check digit");
    assert!(!is_valid("11111111111111"), "repeated digits");
    assert!(!is_valid("abc"));
    // Alphanumeric CNPJ example from the Receita Federal spec.
    assert!(is_valid("12.ABC.345/01DE-35"));
    assert_eq!(format("11222333000181"), "11.222.333/0001-81");
}

#[tokio::test]
async fn looks_up_and_caches() {
    Application::configure()
        .replace_env(Env::default())
        .create()
        .scope(async || {
            let http = client::fake().with(
                "https://minhareceita.org/11222333000181",
                json!({
                    "cnpj": "11222333000181",
                    "razao_social": "ACME LTDA",
                    "nome_fantasia": "Acme",
                    "uf": "SP",
                    "municipio": "SAO PAULO",
                    "descricao_situacao_cadastral": "ATIVA"
                }),
            );
            let cnpj = Cnpj::default();
            let company = cnpj.find("11.222.333/0001-81").await;
            assert_eq!(company.razao_social, "ACME LTDA");
            assert_eq!(company.situacao_cadastral, "ATIVA");
            assert_eq!(company.data["uf"], "SP");
            assert!(cnpj.check("11222333000181").await);
            assert!(!cnpj.check("11222333000182").await);
            assert_eq!(http.sent().len(), 1);
        })
        .await;
}
