// The ported assertions keep Lore's `&path` shape, so they diff cleanly against it.
#![allow(clippy::needless_borrow)]

// SPDX-FileCopyrightText: 2026 Epic Games, Inc.
// SPDX-License-Identifier: MIT
// Ported from Lore's `lore-revision/tests/filter.rs`, at the revision of the
// `lore` submodule, to hold `staging::LoreIgnore` to the same answers: paths
// are plain strings, and the one block that asks about a tree walk's descent,
// which the copy leaves out, is dropped.

mod tests {
    use lore_rs::staging::LoreIgnore as FilterInstance;

    #[test]
    fn empty_filter() {
        let filter = FilterInstance::default();
        assert!(!filter.excludes("", false));
        assert!(!filter.excludes(&"test String", false));
    }

    #[test]
    fn simple_match() {
        let mut filter = FilterInstance::default();
        filter
            .add_exclusion("some/path")
            .expect("Failed filter setup");
        assert!(!filter.excludes("", false));
        assert!(!filter.excludes(&"test String", false));
        assert!(filter.excludes(&"soMe/pAth", true));
        assert!(!filter.excludes(&"sOme", true));
    }

    #[test]
    fn glob_match() {
        let mut filter = FilterInstance::default();
        filter
            .add_exclusion("some/path/*")
            .expect("Failed filter setup");
        assert!(!filter.excludes(&"", false));
        assert!(!filter.excludes(&"test String", false));
        assert!(!filter.excludes(&"sOme/paTh", false));
        assert!(!filter.excludes(&"sOme", true));
        assert!(filter.excludes(&"sOme/pAth/teST", false));
        // `some/path/*` does not match `some/path/test/sub` -- the asterisk does
        // not cross a separator -- but the path is still excluded, because
        // `some/path/test` is, and nothing below an excluded directory is in.
        //
        // Ground truth from git: with `.gitignore` holding `some/path/*`,
        // `git status` reports `some/path/test/sub` as ignored.
        assert!(filter.excludes(&"some/path/test/sub", false));

        let mut filter = FilterInstance::default();
        filter
            .add_exclusion("some/path/**")
            .expect("Failed filter setup");
        assert!(!filter.excludes(&"", false));
        assert!(!filter.excludes(&"test string", false));
        assert!(!filter.excludes(&"some/path", false));
        assert!(!filter.excludes(&"some", true));
        assert!(filter.excludes(&"SOme/paTH/tESt", false));
        assert!(filter.excludes(&"soME/path/t.st/Sub", true));
        assert!(filter.excludes(&"soMe/PAth/test/sub/any/depth.file", false));

        let mut filter = FilterInstance::default();
        filter
            .add_exclusion("some/path/**/*")
            .expect("Failed filter setup");
        assert!(!filter.excludes(&"", false));
        assert!(!filter.excludes(&"test string", false));
        assert!(!filter.excludes(&"some/path", true));
        assert!(!filter.excludes(&"some", true));
        assert!(filter.excludes(&"somE/pATh/test", true));
        assert!(filter.excludes(&"sOme/paTH/test/sub", true));
        assert!(filter.excludes(&"somE/patH/test/sub/any/depth.file", false));

        let mut filter = FilterInstance::default();
        filter
            .add_exclusion("some/[pa]?th/**/*")
            .expect("Failed filter setup");
        assert!(!filter.excludes(&"", false));
        assert!(!filter.excludes(&"test string", false));
        assert!(!filter.excludes(&"some/path", true));
        assert!(!filter.excludes(&"some", true));
        assert!(filter.excludes(&"some/Asth/test", true));
        assert!(filter.excludes(&"sOme/Path/test/sub", true));
        assert!(filter.excludes(&"Some/PPth/test/sub/any/depth.file", false));
    }

    #[test]
    fn last_match_wins() {
        let mut filter = FilterInstance::default();
        filter
            .add_exclusion("some/[pa]?th/**/*")
            .expect("Failed filter setup");
        filter
            .add_inclusion("some/path/this/specific/**/*")
            .expect("Failed filter setup");
        filter
            .add_inclusion("some/path/this/specific/*")
            .expect("Failed filter setup");
        filter
            .add_exclusion("some/path/this/specific/is/excluded")
            .expect("Failed filter setup");
        filter
            .add_exclusion("some/sath/this/specific/is/excluded/*")
            .expect("Failed filter setup");
        assert!(filter.excludes(&"some/path/test", true));
        assert!(filter.excludes(&"soMe/paTH/this/Subdir", true));
        assert!(!filter.excludes(&"some/PAth/this/SPecific/path", true));
        assert!(!filter.excludes(&"some/PAth/this/spEcIfic/not/excluded", true));
        assert!(!filter.excludes(&"sOe/path/this/spEciFic/not/excluded/file.txt", false));
        assert!(filter.excludes(&"sOMe/path/tHIs/specific/is/eXCluded", true));
        assert!(filter.excludes(&"some/sath/THIs/specific/is/exCluDed/file.txt", false));
    }

    /// An excluded directory on the way to a re-included file is excluded, and
    /// still descended.
    ///
    /// This is the split the filter is built around. `excludes` answers "is this
    /// path in the tree"; `should_descend` answers "must a walk look inside
    /// anyway". Before the split, the two were conflated: reaching
    /// `some/path/this/specific/file.txt` was arranged by injecting re-inclusion
    /// lines for each ancestor, which made `excludes` report the ancestors as
    /// *not excluded* -- an answer contradicting the rules the user wrote.
    ///
    /// Ground truth from git for the exclusion itself: with `.gitignore` holding
    /// `some/[pa]?th/**/*`, `git status` reports `some/path/this/x` and
    /// `some/path/x` as ignored. Git also reports
    /// `some/path/this/specific/file.txt` as ignored even with the `!` rule,
    /// because git prunes at the excluded directory and documents re-inclusion
    /// below one as impossible. Lore deliberately departs there -- see
    /// `tests/filter_gitignore.rs`.
    #[test]
    fn directory_reinclusion() {
        let mut filter = FilterInstance::default();
        filter
            .add_exclusion("some/[pa]?th/**/*")
            .expect("Failed filter setup");
        filter
            .add_inclusion("some/path/this/specific/file.txt")
            .expect("Failed filter setup");

        // `some/[pa]?th/**/*` needs at least three components, so the first two
        // levels match nothing and stay in.
        for depth in ["some", "some/path"] {
            let at = depth;
            assert!(!filter.excludes(&at, true), "{depth} as a directory");
            assert!(!filter.excludes(&at, false), "{depth} as a file");
        }

        // From the third level down the exclusion bites, ancestors of the
        // re-included file included.
        for excluded in [
            "some/path/this",
            "sOme/paTH/this",
            "sOMe/PAth/that",
            "Some/Path/that",
            "some/path/this/specific",
            "some/Path/this/SPecific",
        ] {
            let at = excluded;
            assert!(filter.excludes(&at, true), "{excluded} as a directory");
            assert!(filter.excludes(&at, false), "{excluded} as a file");
        }

        // The re-included file itself, reached through both excluded ancestors.
        assert!(!filter.excludes(&"some/PAth/this/SPecific/filE.txt", false));
    }

    #[test]
    fn directory_but_not_files() {
        let mut filter = FilterInstance::default();
        filter
            .add_exclusion("some/path/**/test/")
            .expect("Failed filter setup");
        assert!(filter.excludes(&"Some/pATh/test", true));
        assert!(!filter.excludes(&"some/path/foo.uasset", false));
        assert!(filter.excludes(&"sOme/pATh/sub/tESt", true));
        assert!(!filter.excludes(&"some/path/sub/test", false));
        assert!(filter.excludes(&"sOMe/path/Sub/aNOther/test", true));
        assert!(!filter.excludes(&"some/path/sub/another/test", false));

        filter
            .add_exclusion("second/path/**/test/*/")
            .expect("Failed filter setup");
        assert!(!filter.excludes(&"second/path/test", true));
        assert!(!filter.excludes(&"second/path/foo.uasset", false));
        assert!(!filter.excludes(&"second/path/sub/test", true));
        assert!(!filter.excludes(&"second/path/sub/test", false));
        assert!(filter.excludes(&"Second/Path/sub/tEst/another", true));
        assert!(!filter.excludes(&"second/path/sub/test/another", false));
    }

    #[test]
    fn files_and_directory() {
        let mut filter = FilterInstance::default();
        filter.add_exclusion("test").expect("Failed filter setup");
        // Following the gitignore syntax rules when there is no end slash in the pattern,
        // it should match both files and directories
        assert!(filter.excludes(&"some/path/tESt", true));
        assert!(!filter.excludes(&"some/path/foo.uasset", false));
        assert!(filter.excludes(&"some/path/sub/TEst", true));
        assert!(filter.excludes(&"some/path/sub/teST", false));
        assert!(filter.excludes(&"some/path/sub/another/tESt", true));
        assert!(filter.excludes(&"some/path/sub/another/tesT", false));

        let mut filter = FilterInstance::default();
        filter.add_exclusion("*").expect("Failed filter setup");
        // Following the gitignore syntax rules when there is no end slash in the pattern,
        // it should match both files and directories
        assert!(filter.excludes(&"some/path/test", true));
        assert!(filter.excludes(&"some/path/foo.uasset", false));
        assert!(filter.excludes(&"some/path/sub/test", true));
        assert!(filter.excludes(&"some/path/sub/test", false));
        assert!(filter.excludes(&"some/path/sub/another/test", true));
        assert!(filter.excludes(&"some/path/sub/another/test", false));
    }

    #[test]
    fn root_file() {
        let mut filter = FilterInstance::default();
        filter.add_exclusion("/*").expect("Failed filter setup");
        // `/*` is anchored, so it matches only the top-level entries -- but that
        // excludes `some`, and nothing below an excluded directory is in.
        //
        // Ground truth from git: with `.gitignore` holding `/*`, `git status`
        // reports `some/path/test/x` as ignored.
        assert!(filter.excludes(&"some/path/test", true));
        assert!(filter.excludes(&"some/path/foo.uasset", false));
        // Following the gitignore syntax rules when there is no end slash in the pattern,
        // it should match both files and directories
        assert!(filter.excludes(&"sOme", false));
        assert!(filter.excludes(&"somE", true));

        let mut filter = FilterInstance::default();
        filter.add_exclusion("/test").expect("Failed filter setup");
        assert!(!filter.excludes(&"some/path/test", true));
        assert!(!filter.excludes(&"some/path/foo.uasset", false));
        assert!(!filter.excludes(&"some/path/sub/test", true));
        assert!(!filter.excludes(&"some/path/sub/test", false));
        assert!(!filter.excludes(&"some/path/sub/another/test", true));
        assert!(!filter.excludes(&"some/path/sub/another/test", false));
        assert!(!filter.excludes(&"sometest", false));
        assert!(!filter.excludes(&"sometest", true));
        assert!(filter.excludes(&"tesT", false));
        assert!(filter.excludes(&"tESt", true));
        assert!(!filter.excludes(&"sometest", true));
    }

    #[test]
    fn directory_match() {
        let mut filter = FilterInstance::default();
        filter.add_exclusion("*test/").expect("Failed filter setup");
        assert!(!filter.excludes(&"test", false));
        assert!(filter.excludes(&"tEst", true));
        assert!(!filter.excludes(&"pathtest", false));
        assert!(filter.excludes(&"pathTesT", true));
        assert!(!filter.excludes(&"some/path/test", false));
        assert!(filter.excludes(&"some/path/tESt", true));
        assert!(!filter.excludes(&"pathtester", false));
        assert!(!filter.excludes(&"pathtester", true));
        assert!(!filter.excludes(&"path/tester", false));
        assert!(!filter.excludes(&"path/tester", true));

        let mut filter = FilterInstance::default();
        filter
            .add_exclusion("/*test/")
            .expect("Failed filter setup");
        assert!(!filter.excludes(&"test", false));
        assert!(filter.excludes(&"tEst", true));
        assert!(!filter.excludes(&"pathtest", false));
        assert!(filter.excludes(&"pathtEst", true));
        assert!(!filter.excludes(&"some/path/test", false));
        assert!(!filter.excludes(&"some/path/test", true));
        assert!(!filter.excludes(&"pathtester", false));
        assert!(!filter.excludes(&"pathtester", true));
        assert!(!filter.excludes(&"path/tester", false));
        assert!(!filter.excludes(&"path/tester", true));
    }

    #[test]
    fn gitignore_example() {
        // From https://git-scm.com/docs/gitignore

        // For example, a pattern doc/frotz/ matches doc/frotz directory,
        // but not a/doc/frotz directory;
        // however frotz/ matches frotz and a/frotz that is a directory
        let mut filter = FilterInstance::default();
        filter
            .add_exclusion("doc/frotz/")
            .expect("Failed filter setup");
        assert!(filter.excludes(&"doC/frotz", true));
        assert!(!filter.excludes(&"a/doc/frotz", true));

        let mut filter = FilterInstance::default();
        filter.add_exclusion("frotz/").expect("Failed filter setup");
        assert!(filter.excludes(&"fRotZ", true));
        assert!(filter.excludes(&"A/frOtz", true));

        // A leading "**" followed by a slash means match in all directories.
        // For example, "**/foo" matches file or directory "foo" anywhere,
        // the same as pattern "foo". "**/foo/bar" matches file or directory
        // "bar" anywhere that is directly under directory "foo"
        let mut filter = FilterInstance::default();
        filter.add_exclusion("**/foo").expect("Failed filter setup");
        assert!(filter.excludes(&"foO", false));
        assert!(filter.excludes(&"Foo", true));
        assert!(filter.excludes(&"somE/fOo", false));
        assert!(filter.excludes(&"sOme/fOO", true));
        assert!(filter.excludes(&"some/Foo/Foo", false));
        assert!(filter.excludes(&"sOme/fOo/fOo", true));

        let mut filter = FilterInstance::default();
        filter.add_exclusion("foo").expect("Failed filter setup");
        assert!(filter.excludes(&"Foo", false));
        assert!(filter.excludes(&"fOo", true));
        assert!(filter.excludes(&"some/FoO", false));
        assert!(filter.excludes(&"some/fOo", true));
        assert!(filter.excludes(&"some/foo/foo", false));
        assert!(filter.excludes(&"some/foo/foo", true));

        let mut filter = FilterInstance::default();
        filter
            .add_exclusion("**/foo/bar")
            .expect("Failed filter setup");
        assert!(filter.excludes(&"fOo/baR", false));
        assert!(filter.excludes(&"Foo/bAr", true));
        assert!(filter.excludes(&"some/foO/Bar", false));
        assert!(filter.excludes(&"some/fOO/baR", true));
        assert!(filter.excludes(&"some/foo/Foo/Bar", false));
        assert!(filter.excludes(&"some/fOo/fOO/bAr", true));
        assert!(!filter.excludes(&"some/foo/too/bar", false));
        assert!(!filter.excludes(&"some/foo/too/bar", true));

        // A trailing "/**" matches everything inside. For example,
        // "abc/**" matches all files inside directory "abc",
        // relative to the location of the .gitignore file, with infinite depth.
        let mut filter = FilterInstance::default();
        filter.add_exclusion("abc/**").expect("Failed filter setup");
        assert!(filter.excludes(&"ABc/bar", false));
        assert!(filter.excludes(&"aBC/bar", true));
        assert!(filter.excludes(&"aBc/foo/bar", false));
        assert!(filter.excludes(&"Abc/foo/bar", true));
        assert!(!filter.excludes(&"abc", false));
        assert!(!filter.excludes(&"abc", true));
        assert!(!filter.excludes(&"foo/abc", false));
        assert!(!filter.excludes(&"foo/abc", true));

        // A slash followed by two consecutive asterisks then a slash matches
        // zero or more directories. For example, "a/**/b" matches "a/b",
        // "a/x/b", "a/x/y/b" and so on.
        let mut filter = FilterInstance::default();
        filter.add_exclusion("a/**/b").expect("Failed filter setup");
        assert!(filter.excludes(&"a/B", false));
        assert!(filter.excludes(&"A/b", true));
        assert!(filter.excludes(&"A/x/B", false));
        assert!(filter.excludes(&"a/x/B", true));
        assert!(filter.excludes(&"a/x/y/B", false));
        assert!(filter.excludes(&"A/x/y/b", true));

        // Other consecutive asterisks are considered regular asterisks
        // and will match according to the previous rules.
        let mut filter = FilterInstance::default();
        filter
            .add_exclusion("a/foo**/b")
            .expect("Failed filter setup");
        assert!(!filter.excludes(&"a/b", false));
        assert!(!filter.excludes(&"a/b", true));
        assert!(!filter.excludes(&"a/x/b", false));
        assert!(!filter.excludes(&"a/x/b", true));
        assert!(!filter.excludes(&"a/x/y/b", false));
        assert!(filter.excludes(&"a/foobar/b", true));
        assert!(filter.excludes(&"a/foobar/b", false));
        assert!(!filter.excludes(&"a/foo/bar/b", true));
        assert!(!filter.excludes(&"a/foo/bar", false));

        // The pattern hello.* matches any file or directory whose name
        // begins with hello.
        let mut filter = FilterInstance::default();
        filter
            .add_exclusion("hello.*")
            .expect("Failed filter setup");
        assert!(filter.excludes(&"hello.com", false));
        assert!(filter.excludes(&"hello.com", true));
        assert!(filter.excludes(&"test/hello.", false));
        assert!(filter.excludes(&"test/hello.", true));
        assert!(filter.excludes(&"test/sub/hello.a", false));
        assert!(filter.excludes(&"test/sub/hello.a", true));
        assert!(!filter.excludes(&"test/sub/ahello.a", false));
        assert!(!filter.excludes(&"test/sub/ahello.a", true));

        // If one wants to restrict this only to the directory and not
        // in its subdirectories, one can prepend the pattern with a
        // slash, i.e. /hello.*; the pattern now matches hello.txt,
        // hello.c but not a/hello.java.
        let mut filter = FilterInstance::default();
        filter
            .add_exclusion("/hello.*")
            .expect("Failed filter setup");
        assert!(filter.excludes(&"hello.txt", false));
        assert!(filter.excludes(&"hello.txt", true));
        assert!(filter.excludes(&"hello.c", false));
        assert!(filter.excludes(&"hello.c", true));
        assert!(!filter.excludes(&"a/hello.java", false));
        assert!(!filter.excludes(&"a/hello.java", true));

        // The pattern foo/ will match a directory foo and paths underneath it,
        // but will not match a regular file or a symbolic link foo
        let mut filter = FilterInstance::default();
        filter.add_exclusion("foo/").expect("Failed filter setup");
        assert!(!filter.excludes(&"foo", false));
        assert!(filter.excludes(&"foo", true));
        assert!(filter.excludes(&"foo/path", false));
        assert!(filter.excludes(&"foo/path", true));
        assert!(filter.excludes(&"foo/path/sub", false));
        assert!(filter.excludes(&"foo/path/sub", true));

        // The pattern doc/frotz and /doc/frotz have the same effect in any
        // .gitignore file. In other words, a leading slash is not relevant
        // if there is already a middle slash in the pattern.
        let mut filter = FilterInstance::default();
        filter
            .add_exclusion("doc/frotz")
            .expect("Failed filter setup");
        assert!(filter.excludes(&"doc/frotz", false));
        assert!(filter.excludes(&"doc/frotz", true));
        assert!(!filter.excludes(&"a/doc/frotz", false));
        assert!(!filter.excludes(&"a/doc/frotz", true));

        let mut filter = FilterInstance::default();
        filter
            .add_exclusion("/doc/frotz")
            .expect("Failed filter setup");
        assert!(filter.excludes(&"doc/frotz", false));
        assert!(filter.excludes(&"doc/frotz", true));
        assert!(!filter.excludes(&"a/doc/frotz", false));
        assert!(!filter.excludes(&"a/doc/frotz", true));

        // The pattern foo/*, matches foo/test.json (a regular file),
        // foo/bar (a directory), but it does not match foo/bar/hello.c
        // (a regular file), as the asterisk in the pattern does not
        // match bar/hello.c which has a slash in it.
        let mut filter = FilterInstance::default();
        filter.add_exclusion("foo/*").expect("Failed filter setup");
        assert!(filter.excludes(&"foo/test.json", false));
        assert!(filter.excludes(&"foo/bar", true));
        // The gitignore documentation's point is about the *pattern*: `foo/*`
        // does not match `foo/bar/hello.c`, because the asterisk does not match
        // `bar/hello.c`. That is not the same as the path being included. Git
        // excludes `foo/bar`, never descends into it, and so ignores everything
        // underneath.
        //
        // Ground truth from git: with `.gitignore` holding `foo/*`, `git status`
        // reports `foo/bar/hello.c` as ignored.
        assert!(filter.excludes(&"foo/bar/hello.c", false));
        assert!(filter.excludes(&"foo/bar/hello.c", true));
    }
}
