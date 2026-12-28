//! Hand-drawn end cards in the same palette as the hero.
use super::{Canvas, Rect};

const CROWN: [&[u8; 65]; 25] = [
    b".................................................................",
    b"..............................oopoo....z.........................",
    b".............t......y......oooypypyooozwz...y......t.............",
    b"......d.......t..y........oyyypzwwpyyyoz.......y..t.......d......",
    b"............y.t.ywy......oyyjjpzyypjjyyo......ywy.t.y............",
    b".....y.l..h....t.y......oyjjjjjpopjjjjjyo......y.t....h..l.y.....",
    b".......hl..h....t......oykkjjbkpyokbjjkkyo......t....h..lh.......",
    b".......thl..h...ht...kkykypkbbkzyykbbkyokykk...th...h..lht.......",
    b"....d..khh...h.hlt...zwpkpykbkzwzykbbkyokpyz...tlh.h...hhk..d....",
    b".......kth....thl.t..yzyokypkzyzzyykpyokpzyo..t.lht....htk.......",
    b"..p..lqkkthb.tththlt.kyzyoypyyzkzzypyoypzyok.tlhthtt.bhtkkql..p..",
    b".pzp..hlltt.ktththqt.opzyyoyyyztzzypypyyzypo.tqhthttk.ttllh..pzp.",
    b"..p...thhll.tttthhl.tokzzyyyyyztzyyyyyyyypkot.lhhtttt.llhht...p..",
    b".......tthhhthtthl.h.qypzzyypyyqyyyyppyypkyq.h.lhtththhhtt.......",
    b"..d.....hlthh.kthb..hlyzwzzzzzzzzzzzzzyppkylh..bhtk.hhtlh.....d..",
    b"....bbb.thhllhtth.bhlhoyzooooopywyppoooopyohlhb.htthllhht.bbb....",
    b".......bbtthhhltbbthh.oywzzyyoyzqthpyzzypyo.hhtbbtlhhhttbb.......",
    b"..........kkttthhthhbboyzpyzyoplqthoyzpypyobbhhthhtttkk..........",
    b".........tthhlhhhhlltbbkypozojphttpjoyoyokbbtllhhhhlhhtt.........",
    b"..........thhhhhllkkkkjjwzzyyypptpopyyypojjkkkkllhhhhht..........",
    b"............ttttttrrrsssoyppppppopppppooksssrrrtttttt............",
    b"...................kkkrsukkkrrkkkykkrrkkusrkkk...................",
    b"...................rrrkkrrrssssrkpkssurrrkkrrr...................",
    b"..................kkkk..kkjjrkrrskurrkjkk..kkkk..................",
    b"..............................rr...rr............................",
];

const MEMORIAL: [&[u8; 65]; 25] = [
    b"...............................kkk............d..................",
    b"..............................kyypk..............................",
    b"..............................kzepk..........a.........d.........",
    b".............d...........d....kjook........aa..aaa....did........",
    b"....d.........rrr..............kpk........aiiaaaaaaa...d.........",
    b"............rssssrr............ksk.......aii.aaaaaaa......d......",
    b"...........rsuurussrr..r.......krk.......aiiaaaaaaaaa............",
    b"........rrrrusrkrsssssrrsrkkk..ksk...d..aiiiaaaaaaaaa............",
    b".........rrssrk..rruusssrssrrrrkrk......aiiiaaaaaaaaa.a..........",
    b"...........rrr....rrrsssurrsusrssuk...k.aiiiiaaaaaka..a..........",
    b".........a..rs..rssskrrrsspssorrrrpkkyykabiiiaaaakkk.ba..........",
    b"........aaa..rrrrssrkkarrpozwwzkkkzyywykabiiaiiaaakdbaaa.........",
    b".........a....rrrkk..aaaakpooookykpooyk..abaaaiiikkkbaa..........",
    b".d....k.aaa.....a..k..aaa..kkkkzypkkkk...kabaiiikkkkkaaa.....d...",
    b".....kkkaaaa...aaakkkaaaaa....kiick.....kkkaaadddkkkaaaak...a....",
    b"......k.aaa...aaaaakaaaaaaa.cckieck......kaaaaabkkkkkaakkk.aaa...",
    b".....kkkaaaa...aaskkkaaaaa.cbbkwedk.....kkkaaaaskkkkkkaak..ca....",
    b"....kkkkkaaaa.uaakjkkkaaaaabbbkiedk....kkkkkaaj.kkukkaakkkcaaa...",
    b".....kkkaaaa.jaaaakrkaaaakkakbkiedkk...ckkkaarjkkkkjkkkkkkkaaaa..",
    b"....kkkkkaaaa.jaakkjkkbkkedekkkieeedkkkkkkkkajkkkkjkkkkkkkbaaa...",
    b"...kkkkkkkaaaaasskkkkkkddsccukkddcccbcekkskkkjaassaaaakkkkkaaaa..",
    b"....kkkkkbbbaaaakkkddeedbdbuzuecccbbbaakskukjsssjbbbbkkkkkkkaaaa.",
    b"...kkkkbbbb...kkdbbcccbbaabduccccbbaababcredkkkj......bbbbkaaaa..",
    b"..kkkkkkkkk.kkbbbbaaaaababbbaaaabbbaaabbbbbaaaabkkkk.kkkkkkkaaaa.",
    b"..............kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk..kkkkkkkkkaaaa",
];

// Dawn reflected on a mountain lake.
const DAWN: [&[u8; 65]; 25] = [
    b".......v........................z................................",
    b"................e.........aaaaaaaaaaaaa..........v........d......",
    b"...............dwd.....bbbbpppppzpppppzbbb.......................",
    b"................e..bkbkbbpzpppppyppppyppbbbbbb.......e...........",
    b".........l......ccceekuupppyyyyyyyyyyppppukekcccw.......l........",
    b".........le...cccweeeuupppyyyyzzzzzyyyypppukeeeewwc.....h........",
    b".........h..ddddwweeuupppyyzzzwwwwwzzzyypppuuebeddwdd..lhk.......",
    b"....q...khlddddwddebupppyyzzwwwwwwwwwzzyypzeecceeeweedlhttkv.....",
    b".......ktthlbeeweeecceeeezzwwwwwwwwwwwzzyypbbbbbdddddlhthtkk.....",
    b"....hhkkththlddlddbbbbbweezzzyywwwwwwwwzywbbbbbbdddddddkakhhl....",
    b"....ttttkakdlddhddbbbbbbeewwwwwwwwwwwwweebbbbbbbclcchchlttktt....",
    b"....lttkttlhthkhchbbbbbbbbbyzzzwwwwwwwbbbbbbbbbhchhltlhhttkktl...",
    b"....htkktthhlkthhllbbbhbbbcecwwwwwwzcecbbblbbbhtltttlhttattkkh...",
    b"...ktlkttatthlkattthhltbbbbbbbzwwwbbbbbbbbthhltlhhtkttttakktltk..",
    b"....aaakkataaktthlaaatttvvqqzwwwwwzqqvvvvvvvaaaahttaalhtttkkaa...",
    b"...kthkkttthlktathhvvvqqvvvvhhzzwyzzvhhhhhhvvvvhtatklhttttakhtk..",
    b"t.ktatlatttthltthlhhhhthvhhtvyzwwwzzvvvvvvhhhhtttakhhttattaltatk.",
    b"..akthaattatthhtthhhhvvvvvvvvyzwzzvvvhhhhhhhhvvhttkhtkkbkkkthtk.h",
    b".bkatthkkkbkkthkkkhktttttttthhhhttyyvqhthhhhtthttttakbbkokahttak.",
    b"abbbobaakokbbbkoaaaahvthhhhvvqzyyyvhhhhttttttttvhokbbbakakabbobba",
    b"kaakttakkktkkaaaahttthttttbbbbhvvzzvvhvbbbhtttthhakkkaattakkaaakk",
    b"akkttlhhhhtaaakkkabbtkkaahhhhvvvyvhtthhhhttaakktttttaathhhlttakka",
    b"..kkkaatthkkktttaaaakkkkaaaabbbbqzvvaaaabbbbkkttttakkkkaaaaaakk..",
    b"......kkkaaaahttthaaakaahhhtvvvaaaaaaaattttaaataathhhaaakkk......",
    b".....................bttttaaaabbthhtttaaaabb.....................",
];

#[derive(Clone, Copy)]
pub(super) enum Design {
    Crown,
    Memorial,
    Dawn,
}

pub(super) fn draw(c: &mut Canvas, center: i32, top: i32, scale: i32, design: Design) {
    let rows = match design {
        Design::Crown => &CROWN,
        Design::Memorial => &MEMORIAL,
        Design::Dawn => &DAWN,
    };
    let left = center - 65 * scale / 2;
    for (y, row) in rows.iter().enumerate() {
        for (x, &code) in row.iter().enumerate() {
            let color = match code {
                b'k' => 0x091120,
                b'a' => 0x172739,
                b'b' => 0x273c56,
                b'c' => 0x42607a,
                b'd' => 0x6c90a8,
                b'e' => 0xa5c9d7,
                b'i' => 0xe1f4ef,
                b'r' => 0x722e43,
                b's' => 0xbd4653,
                b'u' => 0xf8775b,
                b't' => 0x155260,
                b'h' => 0x2e8983,
                b'l' => 0x73d4a8,
                b'v' => 0x70dac2,
                b'q' => 0xb9f7c2,
                b'j' => 0x673542,
                b'o' => 0xa6512f,
                b'p' => 0xdb853d,
                b'y' => 0xffc355,
                b'z' => 0xffe891,
                b'w' => 0xfff8d7,
                _ => continue,
            };
            c.fill(
                Rect::new(
                    left + x as i32 * scale,
                    top + y as i32 * scale,
                    scale,
                    scale,
                ),
                color,
            );
        }
    }
}
