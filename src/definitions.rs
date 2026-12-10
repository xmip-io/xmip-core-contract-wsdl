//! A WSDL document read into what it defines: messages, port types or
//! interfaces, bindings, services and their ports or endpoints — and the
//! references between them, which is where a description is unsound. What
//! is read is a view of the document's tree: a name is copied only when an
//! issue names it.

use std::fmt;

use codec::xml::tree::{Document, Node};
use contract::ContractError;

pub const WSDL_11: &str = "http://schemas.xmlsoap.org/wsdl/";
pub const WSDL_20: &str = "http://www.w3.org/ns/wsdl";

/// Which WSDL the document is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    /// `definitions` in the 2001 namespace.
    V11,
    /// `description` in the W3C namespace.
    V20,
}

/// What a description defines, by local name, and what refers to what.
#[derive(Clone, Debug, Default)]
pub struct Definitions<'d> {
    pub version: Option<Version>,
    pub messages: Vec<&'d str>,
    pub port_types: Vec<&'d str>,
    pub bindings: Vec<&'d str>,
    pub services: Vec<&'d str>,
    /// Service and port or endpoint name.
    pub ports: Vec<(&'d str, &'d str)>,
    /// Every reference: what refers, what it refers to and the referred
    /// kind, in document order.
    pub references: Vec<Reference<'d>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reference<'d> {
    pub from: Referrer<'d>,
    pub to_kind: &'static str,
    pub to: &'d str,
}

/// What refers: an operation of a port type, a binding, or a port of a
/// service. Its `Display` is how an issue names it:
/// `operation OrdersPortType/PlaceOrder`, `binding OrdersSoap`,
/// `port OrderService/OrdersPort`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Referrer<'d> {
    Operation {
        port_type: &'d str,
        operation: &'d str,
    },
    Binding(&'d str),
    Port {
        service: &'d str,
        port: &'d str,
    },
}

impl fmt::Display for Referrer<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Operation {
                port_type,
                operation,
            } => write!(f, "operation {port_type}/{operation}"),
            Self::Binding(binding) => write!(f, "binding {binding}"),
            Self::Port { service, port } => write!(f, "port {service}/{port}"),
        }
    }
}

/// `text` as XML, the tree a description is read from.
///
/// # Errors
/// Not well-formed XML.
pub fn document(text: &str) -> Result<Document<'_>, ContractError> {
    Document::parse(text).map_err(|error| ContractError::new(format!("not XML: {error}")))
}

impl<'d> Definitions<'d> {
    /// Read `document` as a WSDL description.
    ///
    /// # Errors
    /// A root that is neither `definitions` nor `description` in a WSDL
    /// namespace.
    pub fn parse(document: &'d Document<'_>) -> Result<Self, ContractError> {
        let root = document.root_element();
        let version = match (root.namespace(), root.local()) {
            (Some(WSDL_11), "definitions") => Version::V11,
            (Some(WSDL_20), "description") => Version::V20,
            (namespace, name) => {
                return Err(ContractError::new(format!(
                    "the root is {name} in {}, not a WSDL description",
                    namespace.unwrap_or("no namespace")
                )));
            }
        };
        let mut definitions = Self {
            version: Some(version),
            ..Self::default()
        };
        for child in root.elements() {
            definitions.read(version, child);
        }
        Ok(definitions)
    }

    fn read(&mut self, version: Version, node: Node<'d>) {
        let name = attribute(node, "name");
        match (version, node.local()) {
            (Version::V11, "message") => self.messages.push(name),
            (Version::V11, "portType") => {
                self.port_types.push(name);
                for operation in named(node, "operation") {
                    let from = Referrer::Operation {
                        port_type: name,
                        operation: attribute(operation, "name"),
                    };
                    for part in operation.elements() {
                        let referred = attribute(part, "message");
                        if !referred.is_empty() {
                            self.refer(from, "message", local(referred));
                        }
                    }
                }
            }
            // A WSDL 2.0 operation refers to schema elements, which are the
            // XML Schema contract's, not to anything the description defines.
            (Version::V20, "interface") => self.port_types.push(name),
            (_, "binding") => {
                self.bindings.push(name);
                let referred = match version {
                    Version::V11 => attribute(node, "type"),
                    Version::V20 => attribute(node, "interface"),
                };
                if !referred.is_empty() {
                    self.refer(Referrer::Binding(name), "portType", local(referred));
                }
            }
            (_, "service") => {
                self.services.push(name);
                let port_name = match version {
                    Version::V11 => "port",
                    Version::V20 => "endpoint",
                };
                for port in named(node, port_name) {
                    let port_name = attribute(port, "name");
                    self.ports.push((name, port_name));
                    let from = Referrer::Port {
                        service: name,
                        port: port_name,
                    };
                    self.refer(from, "binding", local(attribute(port, "binding")));
                }
            }
            _ => {}
        }
    }

    fn refer(&mut self, from: Referrer<'d>, to_kind: &'static str, to: &'d str) {
        self.references.push(Reference { from, to_kind, to });
    }

    /// Every reference to something the description does not define.
    #[must_use]
    pub fn dangling(&self) -> Vec<&Reference<'d>> {
        self.references
            .iter()
            .filter(|reference| {
                let defined = match reference.to_kind {
                    "message" => &self.messages,
                    "portType" => &self.port_types,
                    "binding" => &self.bindings,
                    _ => return false,
                };
                !defined.contains(&reference.to)
            })
            .collect()
    }
}

fn attribute<'d>(node: Node<'d>, name: &str) -> &'d str {
    node.attribute(name).unwrap_or_default()
}

fn named<'a>(node: Node<'a>, name: &'a str) -> impl Iterator<Item = Node<'a>> {
    node.elements().filter(move |child| child.local() == name)
}

/// `tns:Order` as `Order`.
fn local(qualified: &str) -> &str {
    qualified
        .rsplit_once(':')
        .map_or(qualified, |(_, local)| local)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const ORDERS_11: &str = r#"<?xml version="1.0"?>
<definitions name="Orders" targetNamespace="urn:orders" xmlns:tns="urn:orders"
    xmlns="http://schemas.xmlsoap.org/wsdl/"
    xmlns:soap="http://schemas.xmlsoap.org/wsdl/soap/">
  <message name="PlaceOrderIn"><part name="body" element="tns:Order"/></message>
  <message name="PlaceOrderOut"><part name="body" element="tns:Receipt"/></message>
  <portType name="OrdersPortType">
    <operation name="PlaceOrder">
      <input message="tns:PlaceOrderIn"/>
      <output message="tns:PlaceOrderOut"/>
    </operation>
  </portType>
  <binding name="OrdersSoap" type="tns:OrdersPortType">
    <soap:binding style="document" transport="http://schemas.xmlsoap.org/soap/http"/>
  </binding>
  <service name="OrderService">
    <port name="OrdersPort" binding="tns:OrdersSoap">
      <soap:address location="http://example/orders"/>
    </port>
  </service>
</definitions>"#;

    pub(crate) const ORDERS_20: &str = r#"<description xmlns="http://www.w3.org/ns/wsdl"
    targetNamespace="urn:orders" xmlns:tns="urn:orders">
  <interface name="Orders"><operation name="place"/></interface>
  <binding name="OrdersHttp" interface="tns:Orders" type="http://www.w3.org/ns/wsdl/http"/>
  <service name="OrderService" interface="tns:Orders">
    <endpoint name="Main" binding="tns:OrdersHttp" address="http://example/orders"/>
  </service>
</description>"#;

    /// Whether `text` is refused, as XML or as a description.
    fn refused(text: &str) -> bool {
        document(text)
            .and_then(|tree| Definitions::parse(&tree).map(|_| ()))
            .is_err()
    }

    #[test]
    fn both_versions_read_into_their_definitions_and_references() {
        let tree = document(ORDERS_11).expect("WSDL 1.1 should be XML");
        let v11 = Definitions::parse(&tree).expect("WSDL 1.1 should be a description");
        assert_eq!(v11.version, Some(Version::V11));
        assert_eq!(v11.messages, ["PlaceOrderIn", "PlaceOrderOut"]);
        assert_eq!(v11.port_types, ["OrdersPortType"]);
        assert_eq!(v11.bindings, ["OrdersSoap"]);
        assert_eq!(v11.services, ["OrderService"]);
        assert_eq!(v11.ports, [("OrderService", "OrdersPort")]);
        assert_eq!(v11.references.len(), 4);
        let dangling = v11.dangling();
        assert!(dangling.is_empty(), "{dangling:?}");
        let tree = document(ORDERS_20).expect("WSDL 2.0 should be XML");
        let v20 = Definitions::parse(&tree).expect("WSDL 2.0 should be a description");
        assert_eq!(v20.version, Some(Version::V20));
        assert_eq!(v20.port_types, ["Orders"]);
        assert_eq!(v20.ports, [("OrderService", "Main")]);
        let dangling = v20.dangling();
        assert!(dangling.is_empty(), "{dangling:?}");
    }

    #[test]
    fn a_dangling_reference_is_named_and_a_non_wsdl_root_is_refused() {
        let broken = ORDERS_11
            .replace("type=\"tns:OrdersPortType\"", "type=\"tns:Missing\"")
            .replace("message=\"tns:PlaceOrderOut\"", "message=\"tns:Gone\"");
        let tree = document(&broken).expect("the broken description should be XML");
        let definitions = Definitions::parse(&tree).expect("the broken description should be read");
        let dangling = definitions.dangling();
        assert_eq!(dangling.len(), 2);
        assert_eq!(
            dangling[0].from.to_string(),
            "operation OrdersPortType/PlaceOrder"
        );
        assert_eq!(dangling[0].to, "Gone");
        assert_eq!(dangling[1].from.to_string(), "binding OrdersSoap");
        assert_eq!(dangling[1].to, "Missing");
        assert!(refused("<order/>"));
        assert!(refused("<definitions xmlns=\"urn:x\"/>"));
        assert!(refused("<definitions"));
    }
}
