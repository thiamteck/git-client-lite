# A small repository: two branches, two renames of one file, several authors.
rm -f "$1/.none"; R="$1"; [ -d "$R" ] && { echo exists; exit 1; }; mkdir -p "$R/src"; cd "$R"; git init -q -b main; git config user.name Ann; git config user.email ann@example.invalid; git config core.autocrlf false
c(){ git add -A; GIT_AUTHOR_NAME="$1" GIT_AUTHOR_DATE="$2 10:00 +0800" GIT_COMMITTER_DATE="$2 10:00 +0800" git commit -q -m "$3"; }
body(){ for i in $(seq 1 60); do echo "line $i"; done; echo "$1"; }
body one > "src/first [x].txt"; c "Ann Lee" 2026-10-01 "Add the first file"
echo x > other.txt; c "Bob Ray" 2026-10-02 "Fix login [web]"
git mv "src/first [x].txt" src/second.txt; c "Ann Lee" 2026-11-01 "Rename to second"
sed -i 's/^line 5$/line five/' src/second.txt; c "Bob Ray" 2026-12-20 "Change line five"
git switch -q -c feature; echo f > feature.txt; c "Cat" 2026-12-21 "Work on the feature"; git switch -q main
git mv src/second.txt src/third.txt; c "Ann Lee" 2026-12-22 "Rename to third"
git merge -q -m "Merge the feature" feature
sed -i 's/^line 9$/line nine/' src/third.txt; echo new > new.txt
