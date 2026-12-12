from pathlib import Path
import sys,json
sys.path.insert(0,str(Path(__file__).resolve().parents[2]))
from score import score
if __name__ == "__main__":
    case=json.loads(Path(__file__).with_name("cases.json").read_text(encoding="utf-8"))["cases"][int(sys.argv[2])]
    print(json.dumps(score(json.loads(Path(sys.argv[1]).read_text(encoding="utf-8")),case)))
