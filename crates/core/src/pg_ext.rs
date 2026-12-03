//! PostGIS (with postgis_topology) for an installed PostgreSQL.
//! Windows: the official OSGeo bundle for that PostgreSQL major. macOS and Linux: built from the official sources of
//! PostGIS and the libraries it needs (GMP, json-c, GEOS, PROJ), checksum-pinned below.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
use md5::Digest;

use crate::tools::{self, Tool};
use crate::{Os, paths, platform};

/// What `boca postgres ext add` accepts.
pub const AVAILABLE: [&str; 1] = ["postgis"];

// shortcut: pinned versions with their SHA-256 (cross-checked with GitHub's release digests, PROJ's published MD5 and
// GMP's published hash); bump them together when a new PostGIS needs newer libraries.
const SOURCES: [(&[&str], &str); 5] = [
    (
        // kernel.org's GNU mirror first: GNU's own servers often don't answer cloud machines (GitHub's runners).
        &[
            "https://mirrors.kernel.org/gnu/gmp/gmp-6.3.0.tar.xz",
            "https://ftpmirror.gnu.org/gmp/gmp-6.3.0.tar.xz",
            "https://ftp.gnu.org/gnu/gmp/gmp-6.3.0.tar.xz",
            "https://gmplib.org/download/gmp/gmp-6.3.0.tar.xz",
        ],
        "a3c2b80201b89e68616f4ad30bc66aee4927c3ce50e33929ca819d5c43538898",
    ),
    (
        &[
            "https://github.com/json-c/json-c/releases/download/json-c-0.19-20260627/json-c-0.19.tar.gz",
        ],
        "37ad0249902e301bd9052bf712e511fcc6acff4ecaad4b5900aad9ce564e26de",
    ),
    (
        &["https://github.com/libgeos/geos/releases/download/3.15.1/geos-3.15.1.tar.bz2"],
        "8eb6dc2ea78b00c2f5109c6b0dba9e028c60bad42d7b1b0cc9952b12dc71f571",
    ),
    (
        &["https://download.osgeo.org/proj/proj-9.9.0.tar.gz"],
        "791a0610547eeabb17006cfd49cdbd2034f3240f47ed5e88a1031811f4e2bcf3",
    ),
    (
        &["https://download.osgeo.org/postgis/source/postgis-3.7.0.tar.gz"],
        "832bbf50f2b6f57fab053bc9676b3bfe641e5bf966cdcb28c7926f8d4b3c5e04",
    ),
];

/// Extensions in an installed PostgreSQL that BocaServ can add (those whose files are present).
pub fn installed(version: &str) -> Result<Vec<String>> {
    let ext = pg_dir(version)?.join("share").join("extension");
    Ok(AVAILABLE
        .iter()
        .filter(|n| ext.join(format!("{n}.control")).is_file())
        .map(|n| n.to_string())
        .collect())
}

/// Add extensions to an installed PostgreSQL version. A running server needs no restart: `create extension` loads them.
pub fn add(version: &str, names: &[String]) -> Result<()> {
    if let Some(n) = names.iter().find(|n| !AVAILABLE.contains(&n.as_str())) {
        bail!(
            "unknown extension '{n}' (available: {})",
            AVAILABLE.join(", ")
        );
    }
    let pg = pg_dir(version)?;
    if pg.join("share/extension/postgis.control").is_file() {
        return Ok(());
    }
    let work = std::env::temp_dir().join(format!("bocaserv-postgis-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work)?;
    // pg_config reports resolved paths (macOS: /var is /private/var), so work in the resolved one.
    let work = work.canonicalize()?;
    let result = if platform().os == Os::Windows {
        windows_bundle(version, &pg, &work)
    } else {
        build(&pg, &work)
    };
    let _ = fs::remove_dir_all(&work);
    result
}

fn pg_dir(version: &str) -> Result<PathBuf> {
    let dir = paths::tool_dir(Tool::Postgres.name()).join(version);
    if !dir.join("bin").is_dir() {
        bail!("PostgreSQL {version} is not installed");
    }
    Ok(dir)
}

/// Download the first of `urls` that answers into `dir` and check it against `sha256`. Returns the file's path.
fn fetch(urls: &[&str], sha256: &str, dir: &Path) -> Result<PathBuf> {
    let mut last = anyhow!("no download address");
    for url in urls {
        let file = dir.join(url.rsplit('/').next().unwrap());
        match tools::download(url, &file) {
            Ok((got, _)) if got == sha256 => return Ok(file),
            Ok((got, _)) => {
                last = anyhow!("checksum mismatch for {url}: expected {sha256}, got {got}")
            }
            Err(e) => last = e,
        }
        eprintln!("{last:#}");
    }
    Err(last)
}

/// Run one build step in `dir`, showing the end of its output if it fails.
fn step(dir: &Path, program: &str, args: &[&str]) -> Result<()> {
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .with_context(|| {
            format!("running {program} (PostGIS needs a C/C++ compiler, make, cmake and perl)")
        })?;
    if !out.status.success() {
        let log = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let tail: Vec<&str> = log.lines().rev().take(20).collect();
        bail!(
            "building PostGIS failed at `{program} {}` in {}:\n{}",
            args.join(" "),
            dir.display(),
            tail.into_iter().rev().collect::<Vec<_>>().join("\n")
        );
    }
    Ok(())
}

fn build(pg: &Path, work: &Path) -> Result<()> {
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let src = work.join("src");
    let deps = work.join("deps");
    fs::create_dir_all(&src)?;
    for (urls, sha) in SOURCES {
        let file = fetch(urls, sha, work)?;
        step(&src, "tar", &["-xf", &s(&file)])?;
    }
    let dir = |prefix: &str| -> Result<PathBuf> {
        fs::read_dir(&src)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .find(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with(prefix))
            })
            .ok_or_else(|| anyhow!("{prefix} source not found"))
    };
    let jobs = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .to_string();
    let mac = platform().os == Os::Macos;
    // Each library sits next to postgis-3 and finds its neighbours there.
    let origin = if mac { "@loader_path" } else { "$ORIGIN" };
    let prefix = format!("--prefix={}", s(&deps));

    // GMP and json-c are linked into PostGIS; GEOS and PROJ are shared libraries copied next to it.
    let gmp = dir("gmp-")?;
    step(
        &gmp,
        "./configure",
        &[&prefix, "--disable-shared", "--enable-static", "--with-pic"],
    )?;
    step(&gmp, "make", &["-j", &jobs])?;
    step(&gmp, "make", &["install"])?;
    let install_prefix = format!("-DCMAKE_INSTALL_PREFIX={}", s(&deps));
    let rpath = format!("-DCMAKE_INSTALL_RPATH={origin}");
    // Linux: the prebuilt PostgreSQL loads its own, older libstdc++ at startup, so the C++ libraries carry theirs
    // inside, hidden from the rest of the process.
    let hide_cxx = "-static-libstdc++ -Wl,--exclude-libs,ALL";
    let cxx_flags = format!("-DCMAKE_SHARED_LINKER_FLAGS={hide_cxx}");
    for (name, extra) in [
        (
            "json-c-",
            &[
                "-DBUILD_SHARED_LIBS=OFF",
                "-DCMAKE_POSITION_INDEPENDENT_CODE=ON",
                "-DDISABLE_EXTRA_LIBS=ON",
            ][..],
        ),
        ("geos-", &[][..]),
        ("proj-", &["-DENABLE_TIFF=OFF", "-DENABLE_CURL=OFF"][..]),
    ] {
        let d = dir(name)?;
        let mut args = vec![
            "-S",
            ".",
            "-B",
            "build",
            "-DCMAKE_BUILD_TYPE=Release",
            "-DCMAKE_INSTALL_LIBDIR=lib",
            "-DBUILD_TESTING=OFF",
            "-DBUILD_APPS=OFF",
            &install_prefix,
            &rpath,
        ];
        args.extend(extra);
        if !mac {
            args.push(&cxx_flags);
        }
        step(&d, "cmake", &args)?;
        step(&d, "cmake", &["--build", "build", "-j", &jobs])?;
        step(&d, "cmake", &["--install", "build"])?;
    }

    // PostgreSQL's build files break on paths with spaces (the macOS data folder has one): build against a copy.
    let pg_copy = work.join("pg");
    step(work, "cp", &["-a", &s(pg), &s(&pg_copy)])?;
    let pg_config = pg_copy.join("bin/pg_config");
    let pkglibdir =
        String::from_utf8(Command::new(&pg_config).arg("--pkglibdir").output()?.stdout)?;
    let rel_lib = Path::new(pkglibdir.trim())
        .strip_prefix(&pg_copy)
        .context("pg_config --pkglibdir is outside PostgreSQL's folder")?
        .to_path_buf();

    let postgis = dir("postgis-")?;
    // No JIT bitcode (it needs the clang the prebuilt PostgreSQL was built with); PostGIS's extension makefiles
    // otherwise look for PostgreSQL's install-sh in a source tree that isn't there.
    let mut make_vars = vec!["with_llvm=no".to_string(), "MKDIR_P=mkdir -p".to_string()];
    if mac {
        // The prebuilt PostgreSQL names the SDK of the machine it was built on.
        let sdk = Command::new("xcrun").arg("--show-sdk-path").output()?;
        make_vars.push(format!(
            "PG_SYSROOT={}",
            String::from_utf8(sdk.stdout)?.trim()
        ));
    } else {
        // PostGIS links its C++ part (flatgeobuf) with a plain -lstdc++: point it at the static library instead.
        let out = Command::new("g++")
            .arg("-print-file-name=libstdc++.a")
            .output()?;
        let libstdcxx = String::from_utf8(out.stdout)?.trim().to_string();
        make_vars.push(format!("FLATGEOBUF_LIB=$(FLATGEOBUF_LIBPATH) {libstdcxx}"));
    }
    let args = [
        format!("--with-pgconfig={}", s(&pg_config)),
        format!("--with-geosconfig={}", s(&deps.join("bin/geos-config"))),
        format!("--with-projdir={}", s(&deps)),
        format!("--with-jsondir={}", s(&deps)),
        "--without-raster".into(),
        "--without-protobuf".into(),
        // Not picked up from whatever else is installed (Homebrew), so every build is the same.
        "--without-sfcgal".into(),
        "--with-gettext=no".into(),
        format!("GMP_CFLAGS=-I{}", s(&deps.join("include"))),
        format!("GMP_LIBS={}", s(&deps.join("lib/libgmp.a"))),
        // configure copies LDFLAGS into the makefiles: `\$$` survives make and the shell as a literal `$ORIGIN`.
        format!(
            "LDFLAGS=-Wl,-rpath,{}{}",
            origin.replace('$', "\\$$"),
            if mac {
                String::new()
            } else {
                format!(" {hide_cxx}")
            }
        ),
    ];
    step(
        &postgis,
        "./configure",
        &args.iter().map(String::as_str).collect::<Vec<_>>(),
    )?;
    let jobs_arg = format!("-j{jobs}");
    let mut make = vec![jobs_arg.as_str()];
    make.extend(make_vars.iter().map(String::as_str));
    step(&postgis, "make", &make)?;
    let stage = work.join("stage");
    let destdir = format!("DESTDIR={}", s(&stage));
    let mut install = vec!["install", destdir.as_str()];
    install.extend(make_vars.iter().map(String::as_str));
    step(&postgis, "make", &install)?;

    // DESTDIR keeps the absolute install path: the copy's files are under stage/<pg_copy>.
    let staged = stage.join(pg_copy.strip_prefix("/").unwrap_or(&pg_copy));
    let lib = staged.join(&rel_lib);
    for entry in fs::read_dir(deps.join("lib"))? {
        let p = entry?.path();
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        if name.starts_with("libgeos") || name.starts_with("libproj") {
            step(work, "cp", &["-a", &s(&p), &s(&lib)])?;
        }
    }
    // PROJ finds proj.db in ../share/proj next to its library.
    let share = lib.parent().unwrap().join("share");
    fs::create_dir_all(&share)?;
    step(
        work,
        "cp",
        &["-a", &s(&deps.join("share/proj")), &s(&share)],
    )?;
    step(work, "cp", &["-a", &format!("{}/.", s(&staged)), &s(pg)])?;
    Ok(())
}

/// The official OSGeo bundle for this PostgreSQL major, unpacked into PostgreSQL's folder (files PostgreSQL already
/// has are kept).
fn windows_bundle(version: &str, pg: &Path, work: &Path) -> Result<()> {
    let major = version.split('.').next().unwrap_or(version);
    let base = format!("https://download.osgeo.org/postgis/windows/pg{major}/");
    let listing = tools::get_text(&base)?;
    let prefix = format!("postgis-bundle-pg{major}-");
    let file = bundle_name(&listing, &prefix)
        .ok_or_else(|| anyhow!("no PostGIS bundle for PostgreSQL {major} at {base}"))?;
    let url = format!("{base}{file}");
    let md5_want = tools::get_text(&format!("{url}.md5"))?
        .split_whitespace()
        .next()
        .map(str::to_lowercase)
        .ok_or_else(|| anyhow!("empty checksum file for {url}"))?;
    let zip = work.join(&file);
    tools::download(&url, &zip)?;
    // shortcut: OSGeo publishes only MD5 for these bundles (over HTTPS from the same host).
    let mut hasher = md5::Md5::new();
    std::io::copy(&mut fs::File::open(&zip)?, &mut hasher)?;
    let got = hex::encode(hasher.finalize());
    if got != md5_want {
        bail!("checksum mismatch for {url}: expected {md5_want}, got {got}");
    }
    let unpacked = work.join("bundle");
    tools::extract_zip(&zip, &unpacked, 1)?;
    copy_missing(&unpacked, pg)
}

/// Newest `<prefix><version>x64.zip` named in a directory listing.
fn bundle_name(listing: &str, prefix: &str) -> Option<String> {
    listing
        .split('"')
        .filter(|s| s.starts_with(prefix) && s.ends_with("x64.zip"))
        .max_by_key(|s| tools::version_key(&s[prefix.len()..s.len() - "x64.zip".len()]))
        .map(str::to_string)
}

/// Copy `from` into `to`, keeping files that already exist in `to`.
fn copy_missing(from: &Path, to: &Path) -> Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            fs::create_dir_all(&dest)?;
            copy_missing(&entry.path(), &dest)?;
        } else if !dest.exists() {
            fs::copy(entry.path(), &dest)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_newest_bundle() {
        let listing = r#"<a href="postgis-bundle-pg19-3.6.9x64.zip">x</a> <a href="postgis-bundle-pg19-3.7.0x64.zip">
            <a href="postgis-bundle-pg19-3.7.0x64.zip.md5"> <a href="postgis-bundle-pg19x64-setup-3.7.0-4.exe">"#;
        assert_eq!(
            bundle_name(listing, "postgis-bundle-pg19-").as_deref(),
            Some("postgis-bundle-pg19-3.7.0x64.zip")
        );
    }

    #[test]
    fn copy_keeps_existing_files() {
        let t = std::env::temp_dir().join(format!("boca-copy-missing-{}", std::process::id()));
        let (a, b) = (t.join("a"), t.join("b"));
        fs::create_dir_all(a.join("bin")).unwrap();
        fs::create_dir_all(b.join("bin")).unwrap();
        fs::write(a.join("bin/new.dll"), "new").unwrap();
        fs::write(a.join("bin/libxml2.dll"), "bundle").unwrap();
        fs::write(b.join("bin/libxml2.dll"), "postgres").unwrap();
        copy_missing(&a, &b).unwrap();
        assert_eq!(fs::read_to_string(b.join("bin/new.dll")).unwrap(), "new");
        assert_eq!(
            fs::read_to_string(b.join("bin/libxml2.dll")).unwrap(),
            "postgres"
        );
        fs::remove_dir_all(&t).unwrap();
    }
}
