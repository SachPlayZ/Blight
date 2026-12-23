# Blight

Blight lets a borrower change an existing Blend lending position in one signed transaction.

## Language

**Position**:
One borrower's collateral and debt in one Blend pool.
_Avoid_: Account, loan, vault

**Action**:
One of the four changes a borrower can make to a position: collateral swap, debt switch, deleverage or close.
_Avoid_: Operation, flow, strategy

**Operation record**:
The Router's note of the action in progress, which the Receiver must match before it handles a flash loan.
_Avoid_: Op, record, ticket

**Rounding buffer**:
The few extra stroops repaid on a flash loan so that rounding leaves no debt behind.
_Avoid_: Margin, rounding margin

**Minimum health factor**:
The lowest health factor the borrower accepts for the position after an action. It is never below Blend's own floor of 1.00001.
_Avoid_: Target health factor, safety factor

**Target health factor**:
The health factor a deleverage aims for, as opposed to the lowest one the borrower accepts.
_Avoid_: Minimum health factor
