"""Operations that span several parts of the business state.

Domain modules know about one kind of thing each; services combine them
(e.g. shipping an order touches orders, stock, invoices and payments).
Each service function takes the State as its first argument.
"""
