pub mod csv {
    pub fn write_error(error: csv::Error) -> () {
        println!(
            "Fehler. Schreiben in CSV-File nicht möglich. -> Error-Msg: {})",
            error
        );
    }
}
