"""Deliberate faults for `tools/faults.py`: what was paused set going again by the `resume` file.

It is heeded a moment after it was last changed, under the name on its first line, and no link
is followed to one; one that cannot be read is tried again for a while; one that could not be
removed is not heeded as it is; and in a run one left from before is not that run's.
"""

# (file in kernel/src; the right text; the wrong text)
AGAIN = [
    ("again", 'pub const RESUME_FILE: &str = "resume";', 'pub const RESUME_FILE: &str = "resumed";'),
    (
        "again",
        "pub const SETTLED: Duration = Duration::from_millis(300);",
        "pub const SETTLED: Duration = Duration::from_millis(299);",
    ),
    (
        "again",
        "pub const SETTLED: Duration = Duration::from_millis(300);",
        "pub const SETTLED: Duration = Duration::from_millis(301);",
    ),
    ("again", "        if settled < SETTLED {", "        if settled <= SETTLED {"),
    ("again", "            Some((was, since)) if was == is => since,", "            Some((_, since)) => since,"),
    ("again", "        if self.left == Some(is) {", "        if false {"),
    (
        "again",
        "        self.left = self.as_it_is().map(|(_, seen)| seen);\n        if self.left.is_some() {",
        "        self.left = None;\n        if self.as_it_is().is_some() {",
    ),
    (
        "again",
        "            if fs::remove_file(&self.file)\n                .or_else(|_| fs::remove_dir(&self.file))\n                .is_ok()\n            {\n                self.left = None;\n            }\n",
        "",
    ),
    (
        "again",
        "        let Err(error) = fs::remove_file(&self.file).or_else(|_| fs::remove_dir(&self.file)) else {",
        "        let Err(error) = fs::remove_file(&self.file) else {",
    ),
    (
        "again",
        '        if self.as_it_is().is_some() {\n            self.remove("was left from before");\n        }',
        "",
    ),
    ("again", '        self.remove("was heeded");', ""),
    (
        "again",
        "        let name = crate::held::name_in(&bytes).filter(|name| !OWN.contains(&name.as_str()));",
        "        let name = crate::held::name_in(&bytes);",
    ),
    (
        "again",
        "        let name = crate::held::name_in(&bytes).filter(|name| !OWN.contains(&name.as_str()));",
        "        let name: Option<String> = None;",
    ),
    (
        "again",
        "        if let Some(end) = bytes.iter().position(|&byte| byte == b'\\n') {\n            bytes.truncate(end);\n        }\n",
        "",
    ),
    ("again", "        if !about.is_file() {\n            return Some(BY_FILE.to_string());\n        }\n", ""),
    (
        "again",
        "        let about = fs::symlink_metadata(&self.file).ok()?;",
        "        let about = fs::metadata(&self.file).ok()?;",
    ),
    ("again", "const READ_AT_MOST: u64 = 1024;", "const READ_AT_MOST: u64 = 4;"),
    ("again", "            if settled < SETTLED + TRIED {", "            if settled < SETTLED {"),
    ("again", "            if settled < SETTLED + TRIED {", "            if true {"),
    (
        "again",
        "pub const TRIED: Duration = Duration::from_secs(2);",
        "pub const TRIED: Duration = Duration::from_secs(3);",
    ),
    ("run", "    resume.clear();\n    if !plan.confined {", "    if !plan.confined {"),
    ("run", "    resume.clear();\n    for said in resume.take_said() {", "    for said in resume.take_said() {"),
    (
        "run",
        "            if let Some(operator) = resume.asked() {",
        "            if let Some(operator) = resume.asked().filter(|_| false) {",
    ),
    ("run", "broker.operator_resume(&operator, ALL)", "broker.operator_resume(crate::again::BY_FILE, ALL)"),
    ("run", "                resume.heeded();\n", ""),
    (
        "run",
        "    if !plan.confined {\n        say(format!(\n            \"the actors' processes are not confined: one that writes {}",
        "    if false {\n        say(format!(\n            \"the actors' processes are not confined: one that writes {}",
    ),
]
