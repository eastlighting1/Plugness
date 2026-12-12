import unittest
from src.totals import invoice_total


class InvoiceTests(unittest.TestCase):
    def test_one(self):
        self.assertEqual(invoice_total(1000, 1, 300), 1300)

    def test_three(self):
        self.assertEqual(invoice_total(1000, 3, 300), 3300)

    def test_free_shipping(self):
        self.assertEqual(invoice_total(1000, 2, 0), 2000)
