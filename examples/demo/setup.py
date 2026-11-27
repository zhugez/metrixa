"""Create the disposable demo source repository without replacing existing files."""
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parent / "repository"
root.mkdir()  # Refuse to replace an existing repository.
(root / "answer.py").write_text("def add(a, b): return a - b\ndef sub(a, b): return a + b\n")
(root / "verify.py").write_text("import answer, sys\nif sys.argv[1] == 'add': assert answer.add(2, 3) == 5\nelse: assert answer.sub(7, 2) == 5\n")
def git(*args):
    subprocess.run(["git", "-c", "core.hooksPath=/dev/null", "-c", "commit.gpgSign=false", *args], cwd=root, check=True)
git("init", "--quiet")
git("add", ".")
git("-c", "user.name=Metrixa demo", "-c", "user.email=demo@example.invalid", "commit", "--quiet", "-m", "demo baseline")
print(f"Created {root}")
