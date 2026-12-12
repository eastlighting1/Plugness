import copy
import importlib.util
import unittest
from pathlib import Path

path=Path(__file__).with_name('run-compatibility.py')
spec=importlib.util.spec_from_file_location('compatibility_runner',path)
runner=importlib.util.module_from_spec(spec);spec.loader.exec_module(runner)


class MatrixContracts(unittest.TestCase):
    def test_local_parity_scope_is_retained_without_claiming_full_pass(self):
        row={'scenario':'SC-err-frontend-faults','status':'internal_passed',
             'workflow':{'passed':True,'network':{'status':'external_condition'}}}
        self.assertEqual(len(runner.parity_pending([row])),1)
        for bad in (dict(row,status='failed'),dict(row,scenario='SC-unrelated'),
                    dict(row,workflow={'passed':False,'network':{'status':'external_condition'}})):
            with self.assertRaises(ValueError):runner.parity_pending([bad])
        self.assertEqual(runner.parity_pending([{'status':'passed'}]),[])

    def test_current_matrix_and_version_ranges(self):
        matrix=runner.read(runner.ROOT/'hosts/compat/matrix.yaml')
        runner.validate_matrix(matrix)
        self.assertTrue(runner.version_matches('0.1.x','0.1.2'))
        self.assertFalse(runner.version_matches('0.1.x','0.10.0'))
        self.assertFalse(runner.version_matches('main','unknown'))
        self.assertFalse(runner.version_matches('0.1.0','0.1.1'))

    def test_pinned_row_cannot_silently_use_latest_core(self):
        matrix=runner.read(runner.ROOT/'hosts/compat/matrix.yaml')
        matrix['rows'][1]['core']='main'
        with self.assertRaisesRegex(ValueError,'latest core'):runner.validate_matrix(matrix)

    def test_duplicate_and_missing_rows_fail(self):
        matrix=runner.read(runner.ROOT/'hosts/compat/matrix.yaml')
        matrix['rows'].append(copy.deepcopy(matrix['rows'][0]))
        with self.assertRaises(ValueError):runner.validate_matrix(matrix)
        matrix['rows']=matrix['rows'][:1]
        with self.assertRaises(ValueError):runner.validate_matrix(matrix)

    def test_zero_filtered_tests_are_not_smoke_success(self):
        runner.validate_smoke_output('test result: ok. 1 passed; 0 failed; 0 ignored;')
        for text in ('test result: ok. 0 passed; 0 failed;', '0 exit', 'test result: FAILED. 0 passed; 1 failed;'):
            with self.assertRaises(ValueError):runner.validate_smoke_output(text)

if __name__=='__main__':unittest.main()
