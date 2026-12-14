"""MkDocs build hooks for the published documentation site.

`docs/` is written to be read on GitHub, and this file is what keeps the site
faithful to that rather than asking the docs to change. Two differences between
the two renderers are load-bearing enough to fix here:

1. **Heading anchors.** Every cross-page anchor in `docs/` was copied from the
   heading it points at, and those ids are GitHub's: a heading
   ``### `--check double-win` `` is `#--check-double-win`, because GitHub keeps
   the leading hyphens. MkDocs' default slugifier collapses runs of hyphens and
   strips leading ones, so it produces `#check-double-win`, and the link lands
   on the right page without scrolling to anything. `github_slugify` below is
   that same algorithm, so an anchor means the same thing in both places.

2. **Links that leave `docs/`.** Files under `docs/` routinely point at
   `../src/events.rs`, `../../README.md#what-pact-deliberately-is-not` or
   `../scripts/pw` — correct from a checkout, and unresolvable on a site built
   from `docs/` alone, where they 404. `on_page_markdown` turns exactly those
   targets into absolute GitHub URLs: a link that stays inside the docs tree is
   left alone, so MkDocs resolves it and `strict` mode then checks it, and only
   one that escapes the tree is redirected.

Both run in-process, so `mkdocs build` needs no extra dependency and no
`PYTHONPATH` gymnastics — a `!!python/name:` reference from `mkdocs.yml` is
resolved while the YAML is loaded, and the `mkdocs` console script does not put
the repository root on `sys.path` for it.

Everything else — unresolved `.md` links, missing anchors, renamed pages — is
left to `strict` mode and to `scripts/check-docs.sh`, which are the two gates
allowed to fail the build.
"""

from __future__ import annotations

import posixpath
import re
import unicodedata

# Where a link that leaves `docs/` should land: the repository, on the default
# branch, because a published page never describes a tag.
REPO_URL = "https://github.com/chussenot/pact"
REPO_BRANCH = "master"

# `](target)`, target possibly carrying a `#anchor`.
_MARKDOWN_LINK = re.compile(r"\]\((?P<target>[^)\s]+)\)")

DOCS_DIR = "docs"


def github_slugify(value: str, separator: str = "-") -> str:
    """GitHub's heading id for `value`.

    Lowercase; drop every character that is not a letter, digit, combining mark,
    space, hyphen or underscore; then replace each space with `separator`. No
    collapsing and no stripping — GitHub maps one space to one hyphen and leaves
    runs of hyphens alone, which is exactly where this differs from MkDocs'
    default `slugify`.

    `separator` is MkDocs' calling convention, which passes `-`.
    """
    out = []
    for char in value.strip().lower():
        if char.isalnum() or char in " -_" or unicodedata.category(char).startswith("M"):
            out.append(char)
    return "".join(out).replace(" ", separator)


def on_config(config):
    """Install `github_slugify` as the `toc` extension's slugifier.

    The `toc` entry in `mkdocs.yml` cannot name this function directly: it is
    resolved while the config is loaded, before this module is importable, and a
    hook file is the one thing MkDocs resolves by path. Reaching into
    `mdx_configs` after loading does the same job with one moving part fewer.
    """
    config["mdx_configs"].setdefault("toc", {})["slugify"] = github_slugify
    return config


def on_page_markdown(markdown, page, config, files):
    """Point links that leave `docs/` at the GitHub blob instead of at nothing."""
    here = posixpath.dirname(page.file.src_path)

    def rewrite(match: re.Match) -> str:
        target, _, anchor = match.group("target").partition("#")
        anchor = f"#{anchor}" if anchor else ""
        if "://" in target or target.startswith(("mailto:", "/", "#")):
            return match.group(0)
        # Where the link lands relative to the repository root.
        resolved = posixpath.normpath(posixpath.join(DOCS_DIR, here, target))
        inside = resolved == DOCS_DIR or resolved.startswith(DOCS_DIR + "/")
        # `..` here means it left the repository too, and GitHub cannot host it.
        if inside or resolved.startswith(".."):
            return match.group(0)
        return f"]({REPO_URL}/blob/{REPO_BRANCH}/{resolved}{anchor})"

    return _MARKDOWN_LINK.sub(rewrite, markdown)
