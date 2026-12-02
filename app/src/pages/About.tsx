import { getVersion } from "@tauri-apps/api/app";
import { openUrl } from "@tauri-apps/plugin-opener";
import logo from "../logo.svg";
import { Page, useLoad } from "../ui";

const REPO = "https://github.com/siefhesham-boca/bocaserv";

export default function About() {
  const { data: version } = useLoad(getVersion, []);
  return (
    <Page title="About">
      <article className="card about">
        <div className="row">
          <img src={logo} alt="" width={56} height={56} />
          <div className="grow">
            <div className="title">BocaServ{version ? ` ${version}` : ""}</div>
            <div className="sub">A local development environment for PHP and JavaScript: sites over HTTPS, every language and service one click away.</div>
          </div>
        </div>
        <p>
          BocaServ is open source, released under the MIT license.
          <br />
          Coded by <strong>Sief Hesham</strong> from <strong>Boca Pro</strong>.
        </p>
        <div className="row">
          <button className="btn primary" onClick={() => openUrl(REPO)}>
            Source code on GitHub
          </button>
          <button className="btn" onClick={() => openUrl(`${REPO}/releases`)}>
            Releases
          </button>
          <button className="btn" onClick={() => openUrl(`${REPO}/blob/main/LICENSE`)}>
            License
          </button>
        </div>
      </article>
    </Page>
  );
}
