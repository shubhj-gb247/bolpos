//! The sample shop a new install starts with.
use rusqlite::{params, Connection, Result};

const INGREDIENTS: &[(&str, &str, i64, i64)] = &[
    ("Onion", "kg", 8000, 3000), ("Tomato", "kg", 6000, 2000), ("Potato", "kg", 10000, 3000),
    ("Paneer", "kg", 3000, 1000), ("Milk", "L", 12000, 5000), ("Tea leaves", "kg", 1000, 300),
    ("Coffee powder", "kg", 1000, 300), ("Sugar", "kg", 5000, 1000), ("Bread", "pc", 40000, 10000),
    ("Butter", "kg", 1500, 500), ("Cheese slice", "pc", 50000, 15000), ("Maggi noodles", "pc", 30000, 10000),
    ("Oil", "L", 10000, 3000), ("Rice", "kg", 10000, 3000), ("Ice cream", "L", 4000, 1000),
    ("Cold drink bottle", "pc", 48000, 12000), ("Gulab jamun", "pc", 40000, 10000), ("Samosa", "pc", 60000, 20000),
];

type Item = (&'static str, &'static str, i64, &'static str, &'static [(&'static str, i64)]);
#[rustfmt::skip]
const MENU: &[Item] = &[
    ("Masala Chai", "Drinks", 30, "chai, tea, मसाला चाय, चाय, चा", &[("Milk", 100), ("Tea leaves", 5), ("Sugar", 10)]),
    ("Filter Coffee", "Drinks", 40, "coffee, फिल्टर कॉफी, कॉफी", &[("Milk", 100), ("Coffee powder", 8), ("Sugar", 10)]),
    ("Cold Drink", "Drinks", 40, "coke, pepsi, कोल्ड ड्रिंक, ठंडा", &[("Cold drink bottle", 1000)]),
    ("Cold Coffee", "Drinks", 90, "कोल्ड कॉफी", &[("Milk", 200), ("Coffee powder", 10), ("Sugar", 20), ("Ice cream", 50)]),
    ("Samosa", "Snacks", 25, "samose, समोसा, समोसे", &[("Samosa", 1000), ("Oil", 10)]),
    ("Masala Maggi", "Snacks", 80, "maggi, मसाला मैगी, मैगी", &[("Maggi noodles", 1000), ("Onion", 20), ("Tomato", 20)]),
    ("Veg Sandwich", "Snacks", 90, "sandwich, वेज सैंडविच, सैंडविच", &[("Bread", 2000), ("Butter", 10), ("Tomato", 30), ("Onion", 20), ("Potato", 50)]),
    ("Cheese Sandwich", "Snacks", 110, "चीज़ सैंडविच, चीज सैंडविच", &[("Bread", 2000), ("Butter", 15), ("Cheese slice", 2000), ("Tomato", 30)]),
    ("Pav Bhaji", "Mains", 140, "bhaji, पाव भाजी", &[("Potato", 150), ("Tomato", 80), ("Onion", 50), ("Butter", 30), ("Bread", 2000)]),
    ("Paneer Tikka", "Mains", 220, "tikka, पनीर टिक्का", &[("Paneer", 200), ("Onion", 50), ("Oil", 20)]),
    ("Veg Biryani", "Mains", 180, "biryani, वेज बिरयानी, बिरयानी", &[("Rice", 150), ("Onion", 50), ("Potato", 50), ("Oil", 30)]),
    ("Brownie", "Desserts", 150, "ब्राउनी", &[("Ice cream", 80)]),
    ("Gulab Jamun", "Desserts", 60, "jamun, गुलाब जामुन", &[("Gulab jamun", 2000)]),
];

pub fn fill(db: &Connection) -> Result<()> {
    for (name, unit, stock, low) in INGREDIENTS {
        db.execute("INSERT INTO ingredients (name, unit, stock, low) VALUES (?, ?, ?, ?)", params![name, unit, stock, low])?;
    }
    for (name, cat, rupees, aliases, recipe) in MENU {
        db.execute("INSERT INTO menu (name, cat, price, gst, aliases) VALUES (?, ?, ?, 5, ?)", params![name, cat, rupees * 100, aliases])?;
        let item = db.last_insert_rowid();
        for (ing, qty) in *recipe {
            // A misspelt ingredient gives a NULL here, which the table refuses.
            db.execute("INSERT INTO recipe VALUES (?, (SELECT id FROM ingredients WHERE name = ?), ?)", params![item, ing, qty])?;
        }
    }
    Ok(())
}
