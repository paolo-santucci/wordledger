fn main() -> Result<(), Box<dyn std::error::Error>> {
    assert!(cfg!(target_os = "windows"));
    let db = rusqlite::Connection::open_in_memory()?;
    db.execute_batch("CREATE TABLE smoke (n INTEGER NOT NULL); INSERT INTO smoke VALUES (42);")?;
    let value: i64 = db.query_row("SELECT n FROM smoke", [], |row| row.get(0))?;
    assert_eq!(value, 42);
    println!("WORDLEGGER_MSVC_SQLITE_OK");
    Ok(())
}
