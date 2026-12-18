//! Running a built program the way a browser does.

/// JavaScript that prints `logs` and `errors` of a program that runs without
/// `process`. It prints them when `entries` lines have come in and a short time has passed, so
/// a program that is slow on a busy machine is still caught. A program that never prints that
/// many lines is printed after 15 seconds.
pub(super) fn capture(entries: usize) -> String {
    format!(
        "const finish = () => saved.stdout.write(logs.join('|') + '::' + errors.join('|'), \
         () => saved.exit());\n\
         const giveUp = setTimeout(finish, 15000);\n\
         const poll = setInterval(() => {{\n\
         if (logs.length + errors.length >= {entries}) {{\n\
         clearInterval(poll);\n\
         clearTimeout(giveUp);\n\
         setTimeout(finish, 100);\n\
         }}\n\
         }}, 5);"
    )
}
