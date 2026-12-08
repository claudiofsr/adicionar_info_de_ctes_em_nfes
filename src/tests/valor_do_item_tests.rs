use super::*;

fn mock_colunas_com_valor(valor: &str) -> Colunas<'static> {
    Colunas {
        valor_item: valor.to_string().into(),
        ..Default::default()
    }
}

#[test]
fn test_formatos_nativos_e_espacos() {
    assert_eq!(
        mock_colunas_com_valor("1234.56").get_valor_do_item(),
        Some(1234.56)
    );
    assert_eq!(
        mock_colunas_com_valor(" 1234.56 ").get_valor_do_item(),
        Some(1234.56)
    );
    assert_eq!(
        mock_colunas_com_valor("1000").get_valor_do_item(),
        Some(1000.0)
    );
    assert_eq!(
        mock_colunas_com_valor("0.05").get_valor_do_item(),
        Some(0.05)
    );
    assert_eq!(
        mock_colunas_com_valor("-10.50").get_valor_do_item(),
        Some(-10.5)
    );
    assert_eq!(
        mock_colunas_com_valor("1.23e4").get_valor_do_item(),
        Some(12300.0)
    );
}

#[test]
fn test_rejeita_invalidos_nao_finitos_e_formato_legado() {
    assert_eq!(mock_colunas_com_valor("").get_valor_do_item(), None);
    assert_eq!(mock_colunas_com_valor("<N/D>").get_valor_do_item(), None);
    assert_eq!(mock_colunas_com_valor("abc").get_valor_do_item(), None);
    assert_eq!(mock_colunas_com_valor("1.234,56").get_valor_do_item(), None);
    assert_eq!(mock_colunas_com_valor("1e999").get_valor_do_item(), None);
    assert_eq!(mock_colunas_com_valor("-1e999").get_valor_do_item(), None);
    assert_eq!(mock_colunas_com_valor("NaN").get_valor_do_item(), None);
}
