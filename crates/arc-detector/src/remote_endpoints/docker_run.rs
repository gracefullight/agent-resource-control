//! `docker run` on the same endpoint evidence as `docker build`, without a
//! builder: the container runs on the selected engine, so its placement is
//! that engine's. Only a closed set of ordinary options is understood; any
//! other option leaves the command ambiguous, exactly as for a build.
use super::{fact, option, remote, single_place, Place};
use crate::{Classification, EndpointContext, EndpointKind, JobClass, Reason};

/// Options that take no value.
const FLAGS: [&str; 10] = [
    "--rm",
    "-i",
    "-t",
    "-it",
    "-ti",
    "-d",
    "--detach",
    "--init",
    "--interactive",
    "--tty",
];
/// Options that take one value (`--name x` or `--name=x`).
const VALUED: [&str; 14] = [
    "--name",
    "-e",
    "--env",
    "-p",
    "--publish",
    "-v",
    "--volume",
    "-w",
    "--workdir",
    "--network",
    "--platform",
    "-u",
    "--user",
    "--entrypoint",
];

/// The placement of `docker [--context|--host] run [options] IMAGE [COMMAND]`
/// from the selected engine's fact. `args` follow the `run` word.
pub(super) fn classify(
    args: &[String],
    cli_context: Option<&str>,
    cli_host: Option<&str>,
    context: &EndpointContext,
) -> Option<Classification> {
    let mut at = 0;
    while let Some(arg) = args.get(at) {
        if !arg.starts_with('-') {
            break;
        }
        if !FLAGS.contains(&arg.as_str()) {
            // Anything but a listed value option is unresolved.
            option(args, &mut at, &VALUED)??;
        }
        at += 1;
    }
    args.get(at).filter(|image| !image.is_empty())?;

    let env = &context.environment;
    let env_context = env
        .get("DOCKER_CONTEXT")
        .filter(|v| !v.is_empty())
        .map(String::as_str);
    let env_host = env
        .get("DOCKER_HOST")
        .filter(|v| !v.is_empty())
        .map(String::as_str);
    let host = cli_host.or_else(|| {
        if cli_context.is_none() || cli_context == Some("default") {
            env_host
        } else {
            None
        }
    });
    let selector = cli_context
        .or(cli_host)
        .or(env_host)
        .or(env_context)
        .unwrap_or("@current");
    let engine = fact(context, EndpointKind::DockerContext, selector)?;
    if host.is_some_and(|host| engine.endpoints.as_slice() != [host]) {
        return None;
    }
    Some(match single_place(engine, context)? {
        Place::Local => Classification::new(JobClass::Build, Reason::LocalEndpointBuild),
        Place::Remote => remote(Reason::RemoteEndpointExec),
    })
}
