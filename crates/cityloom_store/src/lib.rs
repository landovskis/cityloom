//! What CityLoom's programs share: the database and its migrations, the crypto that seals what is stored, and the rules
//! over what is kept. No web framework.
pub mod accounts;
pub mod area;
pub mod clock;
pub mod crypto;
pub mod db;
pub mod facts;
pub mod share;
pub mod shutdown;
pub mod work;
