"""All in-memory business state for one run."""
import copy

from .settings import Settings
from .domain.annotations import Annotations
from .domain.audit import AuditLog
from .domain.bills import Bills
from .domain.bins import Bins
from .domain.books import Books
from .domain.calendar import Clock
from .domain.carriers import Carriers
from .domain.categories import Categories
from .domain.counts import Counts
from .domain.currencies import Currencies
from .domain.customers import Customers
from .domain.discounts import Discounts
from .domain.invoices import Invoices
from .domain.jobs import Jobs
from .domain.notifications import Notifications
from .domain.orders import Orders
from .domain.credits import CreditBook
from .domain.packing import Cartons
from .domain.places import Places
from .domain.pricing import PriceBook
from .domain.products import Catalogue
from .domain.promotions import Promotions
from .domain.purchasing import PurchaseOrders
from .domain.quotes import Quotes
from .domain.reps import Reps
from .domain.standing import StandingOrders
from .domain.stock import Stock
from .domain.suppliers import Suppliers
from .domain.tax import TaxClasses
from .domain.transfers import Transfers
from .domain.users import Users
from .domain.warehouses import Warehouses


class State:
    def __init__(self):
        self.settings = Settings()
        self.clock = Clock()
        self.catalogue = Catalogue()
        self.categories = Categories()
        self.prices = PriceBook()
        self.discounts = Discounts()
        self.promotions = Promotions()
        self.carriers = Carriers()
        self.places = Places()
        self.currencies = Currencies()
        self.users = Users()
        self.notifications = Notifications()
        self.jobs = Jobs()
        self.standing = StandingOrders()
        self.reps = Reps()
        self.counts = Counts()
        self.bins = Bins()
        self.cartons = Cartons()
        self.tax_classes = TaxClasses()
        self.customers = Customers()
        self.warehouses = Warehouses()
        self.stock = Stock()
        self.orders = Orders()
        self.invoices = Invoices()
        self.credits = CreditBook()
        self.suppliers = Suppliers()
        self.books = Books()
        self.audit = AuditLog()
        self.purchase_orders = PurchaseOrders()
        self.quotes = Quotes()
        self.transfers = Transfers()
        self.annotations = Annotations()
        self.bills = Bills()
        self.snapshots = {}  # name -> Snapshot; not part of what they copy
        self._stamps = 0
        self._wire()

    def _wire(self):
        """Connect parts that need to know about each other. Done again on a
        copy, so that the connections point at the copy's own parts."""
        self.stock.qty_text = self.catalogue.qty_text
        self.stock.today = lambda: self.clock.today
        self.quotes.today = lambda: self.clock.today
        self.stock.parts = self.catalogue.parts
        from .services.events import stock_watch
        self.stock.watch = stock_watch(self)
        self.clock.listeners = [self.catalogue.refresh_prices]
        self.settings._apply()

    def stamp(self, record):
        """Mark ``record`` with the order in which documents were made, across
        kinds (invoices, payments, credit notes), and return it."""
        self._stamps += 1
        record.stamp = self._stamps
        return record

    def copy(self):
        """A deep copy of the business state, without audit log or snapshots."""
        keep = self.audit, self.snapshots
        self.audit, self.snapshots = None, {}
        try:
            twin = copy.deepcopy(self)
        finally:
            self.audit, self.snapshots = keep
            self._wire()
        twin._wire()
        return twin
