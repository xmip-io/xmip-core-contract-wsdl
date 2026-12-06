# xmip-core-contract-wsdl

WSDL (Web Services Description Language) content contract: a sound service description always, 1.1 or 2.0, every reference landing; defining a bound service and port when a Location names one. A technology of [xmip-core-contract](https://github.com/xmip-io/xmip-core-contract).

A sound description is well-formed XML (Extensible Markup Language) whose
root is WSDL 1.1's `definitions` or WSDL 2.0's `description`, in which a
binding lands on the port type or interface it names, a port or endpoint on
its binding, and an operation on its messages. Bound to `OrderService`,
every description defines that service, and `OrderService/OrdersPort` that
port or endpoint of it. A description's `types` are not held to the XML
Schema yet.

## The declaration

`src/declaration.rs`: `SETTINGS`, `reference`, the service a description
must define, and `NAME`, `wsdl`, the word a Validate step's `format` names
it by ([Adding a contract](../doc/adding-a-contract.md#the-declaration)).

## Verification

The included workflow is manual-only and calls the versioned shared workflow at
`xmip-io/.github@v1`.
