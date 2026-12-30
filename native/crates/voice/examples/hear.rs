//! Downloads the voice pack if needed and prints what it hears: cargo run -p bolpos-voice --example hear -- <pack folder>
fn main() -> Result<(), String> {
    let ear = bolpos_voice::Listener::new(std::env::args().nth(1).ok_or("Which folder is the voice pack in?")?.into());
    if ear.now() == bolpos_types::Voice::Missing {
        ear.download()?;
    }
    println!("Speak now");
    println!("{}", ear.listen()?);
    Ok(())
}
