"""Minimal Python API check matching the quickstart-walkthrough CLI steps."""
import sys
import plugness


def main() -> None:
    project_root = sys.argv[1] if len(sys.argv) > 1 else "./my-agent"
    client = plugness.open_sync(project_root)
    try:
        validation = client.validate()
        effective = client.reader.query(
            {"operation": "effective_config", "role": "explorer"}
        )
        cfg = effective["result"]["configuration"]
        print("Snapshot ID :", validation["snapshot_id"])
        print("Fence fs    :", cfg["fence"]["fs"])
        print("Tools       :", cfg["tools"])
        print("Policies    :", cfg["policy"])
    finally:
        client.close()


if __name__ == "__main__":
    main()
