import hashlib
import importlib.util
import io
import tarfile
import tempfile
import unittest
from pathlib import Path

spec=importlib.util.spec_from_file_location('compatibility_harness',Path(__file__).with_name('compatibility-harness.py'))
harness=importlib.util.module_from_spec(spec);spec.loader.exec_module(harness)

class SourceExtraction(unittest.TestCase):
    def archive(self,root,entries):
        path=root/'source.tar'
        with tarfile.open(path,'w') as archive:
            for name,kind in entries:
                member=tarfile.TarInfo(name)
                if kind=='link':member.type=tarfile.SYMTYPE;member.linkname='../../outside'
                else:member.size=3
                archive.addfile(member,None if kind=='link' else io.BytesIO(b'abc'))
        return path,hashlib.sha256(path.read_bytes()).hexdigest()

    def test_verified_source_extracted_and_destination_not_reused(self):
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder);archive,digest=self.archive(root,[('Implement/Cargo.toml','file')])
            source=harness.extract(archive,root/'out',digest)
            self.assertEqual((source/'Cargo.toml').read_bytes(),b'abc')
            with self.assertRaises(ValueError):harness.extract(archive,root/'out',digest)

    def test_rejects_unsafe_members_before_any_extraction(self):
        for entries in [[('../outside','file')],[('/Implement/file','file')],[('Implement/a','link')],[('Implement/A','file'),('Implement/a','file')],[('Other/file','file')],[('Implement/C:escape','file')],[('Implement/a\\b','file')]]:
            with self.subTest(entries=entries),tempfile.TemporaryDirectory() as folder:
                root=Path(folder);archive,digest=self.archive(root,entries)
                with self.assertRaises(ValueError):harness.extract(archive,root/'out',digest)
                self.assertFalse((root/'out').exists())

    def test_wrong_hash_and_invalid_targets_cannot_start_build(self):
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder);archive,_=self.archive(root,[('Implement/file','file')])
            with self.assertRaisesRegex(ValueError,'hash'):harness.extract(archive,root/'out','0'*64)
        with self.assertRaisesRegex(ValueError,'below Implement'):
            harness.build('missing','0'*64,Path(tempfile.gettempdir())/'out',{})

if __name__=='__main__':unittest.main()
