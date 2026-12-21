//! Command line arguments.

use std::path::PathBuf;

pub const USAGE: &str = "\
Oligisto, un navegador web sobre el motor Gosub

Uso: oligisto [OPCIONES] [URL]...

Opciones:
  --incognito       Abre una ventana de incógnito
  --profile <DIR>   Carpeta del perfil (ajustes, marcadores, historial, cookies)
  -h, --help        Muestra esta ayuda
  -V, --version     Muestra la versión

Sin URL se abre la página de inicio.";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    pub profile: Option<PathBuf>,
    pub incognito: bool,
    pub urls: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Run(Args),
    Help,
    Version,
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, String> {
    let mut out = Args::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "--incognito" => out.incognito = true,
            "--profile" => {
                let dir = args.next().ok_or("--profile necesita una carpeta")?;
                out.profile = Some(PathBuf::from(dir));
            }
            _ if arg.starts_with('-') => return Err(format!("opción desconocida: {arg}")),
            _ => out.urls.push(arg),
        }
    }
    Ok(Command::Run(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> Result<Command, String> {
        parse(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn urls_and_profile() {
        assert_eq!(
            run(&["--profile", "/tmp/p", "--incognito", "gosub.io", "example.com"]),
            Ok(Command::Run(Args {
                profile: Some("/tmp/p".into()),
                incognito: true,
                urls: vec!["gosub.io".into(), "example.com".into()],
            }))
        );
    }

    #[test]
    fn bad_options_are_errors() {
        assert!(run(&["--profile"]).is_err());
        assert!(run(&["--nada"]).is_err());
    }

    #[test]
    fn help_wins() {
        assert_eq!(run(&["gosub.io", "--help"]), Ok(Command::Help));
    }
}
