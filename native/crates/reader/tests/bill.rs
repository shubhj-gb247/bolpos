//! With pretended answers, so nothing is sent and nothing is paid.
use anthropic::{transport::mock::MockHttpClient, types::beta::messages::BetaMessage, Client};
use bolpos_reader::read_bill;
use bolpos_types::*;

fn shelf() -> (Vec<Ingredient>, Vec<Vendor>) {
    let i = |id, name: &str, unit: &str, makes| Ingredient { id, name: name.into(), unit: unit.into(), makes, ..Default::default() };
    (vec![i(3, "Paneer", "kg", 0), i(4, "Milk", "L", 0), i(5, "Gravy", "kg", 2000)], vec![Vendor { id: 7, name: "Sharma Dairy".into(), ..Default::default() }])
}

fn ask(api: &MockHttpClient) -> Result<SupplierBill, String> {
    let (i, v) = shelf();
    let client = Client::builder().api_key("test").max_retries(0).http_client(api.clone()).build().unwrap();
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(read_bill(&client, "/9j/", &i, &v))
}

#[test]
fn lines_become_a_proposal() {
    let api = MockHttpClient::new();
    let said = r#"{"is_bill":true,"vendor_id":7,"vendor_name":"शर्मा डेयरी","bill_number":"17","total_rupees":1470.5,"lines":[
        {"text":"पनीर 2.5 kg","ingredient_id":3,"name":"Paneer","unit":"kg","quantity":2.5,"amount_rupees":800,"clear":true},
        {"text":"दूध 10","ingredient_id":4,"name":"Milk","unit":"kg","quantity":10,"amount_rupees":600,"clear":true},
        {"text":"खोया","ingredient_id":99,"name":"Khoya","unit":"kg","quantity":-1,"amount_rupees":70.5,"clear":false}]}"#;
    api.push_message(BetaMessage::mock(said));
    let b = ask(&api).unwrap();
    assert_eq!((b.vendor, b.vendor_name.as_str(), b.no.as_str(), b.total), (7, "Sharma Dairy", "17", 147050));
    let l: Vec<_> = b.lines.iter().map(|l| (l.ing, l.name.as_str(), l.unit.as_str(), l.qty, l.price, l.sure)).collect();
    // Milk came back in kg and is counted in litres, so its amount is asked for.
    assert_eq!(l, [(3, "Paneer", "kg", 2500, 80000, true), (4, "Milk", "L", 0, 60000, false), (0, "Khoya", "kg", 0, 7050, false)]);

    let sent = format!("{:?}", api.requests()[0]);
    assert!(sent.contains("claude-opus-5-6"), "{sent}");
}

#[test]
fn failures_say_what_to_do() {
    let api = MockHttpClient::new();
    api.push_json(401, r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#);
    assert!(ask(&api).unwrap_err().contains("key was not accepted"));
    api.push_json(529, r#"{"type":"error","error":{"type":"overloaded_error","message":"busy"}}"#);
    assert!(ask(&api).unwrap_err().contains("busy"));
    api.push_message(BetaMessage::mock(r#"{"is_bill":false,"vendor_id":0,"vendor_name":"","bill_number":"","total_rupees":0,"lines":[]}"#));
    assert!(ask(&api).unwrap_err().contains("No bill was found"));
    api.push_message(BetaMessage::mock("Sorry"));
    assert!(ask(&api).unwrap_err().contains("could not read"));
}
