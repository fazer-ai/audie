//! AT-SPI, over D-Bus with no C library.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::ops::Range;

use audie_inplace::gnome::CoordType;
use audie_inplace::space::{AtSpi, Rect};
use serde::Serialize;
use serde::de::DeserializeOwned;
use zbus::fdo;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Type};

use super::Linux;
use super::bus::{self, Address};
use crate::host::{Answer, AppInfo, Node, Silence, States, Tree};

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const APPLICATION: &str = "org.a11y.atspi.Application";
const COLLECTION: &str = "org.a11y.atspi.Collection";
const COMPONENT: &str = "org.a11y.atspi.Component";
const HYPERLINK: &str = "org.a11y.atspi.Hyperlink";
const HYPERTEXT: &str = "org.a11y.atspi.Hypertext";
const TEXT: &str = "org.a11y.atspi.Text";

const REGISTRY: Address<'static> = Address {
    name: "org.a11y.atspi.Registry",
    path: "/org/a11y/atspi/accessible/root",
};
const BUS: Address<'static> = Address {
    name: "org.freedesktop.DBus",
    path: "/org/freedesktop/DBus",
};
/// The object that stands for none.
const NULL: &str = "/org/a11y/atspi/null";

/// Bits of a state set, from `AtspiStateType`.
const ACTIVE: u32 = 1;
const FOCUSED: u32 = 12;
const SHOWING: u32 = 25;

/// Of `AtspiRole`: scroll pane, viewport, document frame, document web.
const VIEWPORTS: [u32; 4] = [49, 68, 82, 95];

/// Of `AtspiCollectionMatchType` and `AtspiCollectionSortOrder`.
const MATCH_ALL: i32 = 1;
const CANONICAL: u32 = 1;

/// An object as the protocol writes it.
type Reference = (String, OwnedObjectPath);

impl Linux {
    fn ask<B, R>(&self, node: &Node, interface: &str, method: &str, body: &B) -> Answer<R>
    where
        B: Serialize + Type,
        R: DeserializeOwned + Type,
    {
        bus::call(&self.accessibility, node.address(), interface, method, body).map_err(silence)
    }

    fn read<T>(&self, node: &Node, interface: &str, name: &str) -> Answer<T>
    where
        T: TryFrom<OwnedValue>,
        zbus::Error: From<T::Error>,
    {
        bus::property(&self.accessibility, node.address(), interface, name).map_err(silence)
    }
}

impl Node {
    fn address(&self) -> Address<'_> {
        Address {
            name: &self.bus,
            path: &self.path,
        }
    }

    fn from_reference((bus, path): Reference) -> Option<Self> {
        (!bus.is_empty() && path.as_str() != NULL).then(|| Self {
            bus,
            path: path.to_string(),
        })
    }
}

fn nodes(references: Vec<Reference>) -> Vec<Node> {
    references
        .into_iter()
        .filter_map(Node::from_reference)
        .collect()
}

fn silence(error: zbus::Error) -> Silence {
    match error {
        zbus::Error::InputOutput(error) if error.kind() == ErrorKind::TimedOut => Silence::TimedOut,
        // The bus closed the connection: no app answers through it again.
        zbus::Error::InputOutput(_) => Silence::Gone,
        zbus::Error::MethodError(name, ..) => match name.as_str() {
            "org.freedesktop.DBus.Error.UnknownObject"
            | "org.freedesktop.DBus.Error.ServiceUnknown"
            | "org.freedesktop.DBus.Error.NameHasNoOwner"
            | "org.freedesktop.DBus.Error.NoReply" => Silence::Gone,
            _ => Silence::Refused,
        },
        zbus::Error::FDO(error) if matches!(*error, fdo::Error::UnknownObject(_)) => Silence::Gone,
        _ => Silence::Refused,
    }
}

fn wire(from: CoordType) -> u32 {
    match from {
        CoordType::Screen => 0,
        CoordType::Window => 1,
    }
}

fn rect((x, y, w, h): (i32, i32, i32, i32)) -> Rect<AtSpi> {
    Rect::new(x.into(), y.into(), w.into(), h.into())
}

fn bit(sets: &[u32], state: u32) -> bool {
    sets.get(state as usize / 32)
        .is_some_and(|set| set & (1 << (state % 32)) != 0)
}

impl Tree for Linux {
    fn apps(&self) -> Answer<Vec<Node>> {
        self.children(&Node {
            bus: REGISTRY.name.to_owned(),
            path: REGISTRY.path.to_owned(),
        })
    }

    fn app_info(&self, app: &Node) -> Answer<AppInfo> {
        Ok(AppInfo {
            name: self.read(app, ACCESSIBLE, "Name")?,
            toolkit: self.read(app, APPLICATION, "ToolkitName")?,
        })
    }

    fn process(&self, app: &Node) -> Answer<u32> {
        let method = "GetConnectionUnixProcessID";
        bus::call(&self.accessibility, BUS, BUS.name, method, &app.bus).map_err(silence)
    }

    fn children(&self, node: &Node) -> Answer<Vec<Node>> {
        self.ask(node, ACCESSIBLE, "GetChildren", &()).map(nodes)
    }

    fn parent(&self, node: &Node) -> Answer<Option<Node>> {
        let value: OwnedValue = self.read(node, ACCESSIBLE, "Parent")?;
        parent_in(value)
    }

    fn is_viewport(&self, node: &Node) -> Answer<bool> {
        let role: u32 = self.ask(node, ACCESSIBLE, "GetRole", &())?;
        Ok(VIEWPORTS.contains(&role))
    }

    fn states(&self, node: &Node) -> Answer<States> {
        let sets: Vec<u32> = self.ask(node, ACCESSIBLE, "GetState", &())?;
        Ok(States {
            active: bit(&sets, ACTIVE),
            focused: bit(&sets, FOCUSED),
            showing: bit(&sets, SHOWING),
        })
    }

    fn poke(&self, node: &Node) -> Answer<()> {
        let _attributes: HashMap<String, String> =
            self.ask(node, ACCESSIBLE, "GetAttributes", &())?;
        Ok(())
    }

    fn find_focused(&self, root: &Node) -> Answer<Option<Node>> {
        // States, attributes, roles and interfaces, each with how it is matched.
        let rule = (
            [1_i32 << FOCUSED, 0].as_slice(),
            MATCH_ALL,
            HashMap::<String, String>::new(),
            MATCH_ALL,
            [0_i32; 0].as_slice(),
            MATCH_ALL,
            [""; 0].as_slice(),
            MATCH_ALL,
            false,
        );
        let (one, whole_tree) = (1_i32, true);
        let found: Vec<Reference> = self.ask(
            root,
            COLLECTION,
            "GetMatches",
            &(rule, CANONICAL, one, whole_tree),
        )?;
        Ok(nodes(found).into_iter().next())
    }

    fn extents(&self, node: &Node, from: CoordType) -> Answer<Rect<AtSpi>> {
        // One value that is a structure, where a range answers with four.
        let (extents,): ((i32, i32, i32, i32),) =
            self.ask(node, COMPONENT, "GetExtents", &wire(from))?;
        Ok(rect(extents))
    }

    fn selection(&self, node: &Node) -> Answer<Option<Range<i32>>> {
        let count: i32 = self.ask(node, TEXT, "GetNSelections", &())?;
        if count < 1 {
            return Ok(None);
        }
        let (start, end): (i32, i32) = self.ask(node, TEXT, "GetSelection", &0_i32)?;
        Ok((start < end).then_some(start..end))
    }

    fn length(&self, node: &Node) -> Answer<i32> {
        self.read(node, TEXT, "CharacterCount")
    }

    fn text(&self, node: &Node, range: Range<i32>) -> Answer<String> {
        // -1 is the end of the text. Not every toolkit takes an offset past it.
        let end = if range.end == i32::MAX { -1 } else { range.end };
        self.ask(node, TEXT, "GetText", &(range.start, end))
    }

    fn embedded(&self, node: &Node, offset: i32) -> Answer<Node> {
        let index: i32 = self.ask(node, HYPERTEXT, "GetLinkIndex", &offset)?;
        let link: Reference = self.ask(node, HYPERTEXT, "GetLink", &index)?;
        let link = Node::from_reference(link).ok_or(Silence::Gone)?;
        let object: Reference = self.ask(&link, HYPERLINK, "GetObject", &0_i32)?;
        Node::from_reference(object).ok_or(Silence::Gone)
    }

    fn range_extents(
        &self,
        node: &Node,
        range: Range<i32>,
        from: CoordType,
    ) -> Answer<Rect<AtSpi>> {
        self.ask(
            node,
            TEXT,
            "GetRangeExtents",
            &(range.start, range.end, wire(from)),
        )
        .map(rect)
    }
}

/// What the app answered, which can have any shape.
fn parent_in(value: OwnedValue) -> Answer<Option<Node>> {
    let reference = Reference::try_from(value).map_err(|_| Silence::Refused)?;
    Ok(Node::from_reference(reference))
}

#[cfg(test)]
mod tests {
    use zbus::zvariant::{ObjectPath, Value};

    use super::*;

    #[test]
    fn a_parent_with_a_part_missing_is_refused_with_no_panic() {
        let path = ObjectPath::try_from("/org/a11y/atspi/accessible/1").unwrap();
        let whole = Value::from((":1.7", path)).try_into_owned().unwrap();
        let short = Value::from((":1.7",)).try_into_owned().unwrap();

        assert!(matches!(parent_in(whole), Ok(Some(_))));
        assert!(matches!(parent_in(short), Err(Silence::Refused)));
    }
}
