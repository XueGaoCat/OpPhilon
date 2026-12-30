mod cli;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Err(error) = cli::run(false).await {
        eprintln!("启动失败    {error}");
        std::process::exit(1);
    }
}
